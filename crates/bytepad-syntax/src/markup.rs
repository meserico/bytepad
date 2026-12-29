use crate::frame::{Frame, Tag};
use crate::language::Fold;
use crate::lexer::Cursor;
use crate::{Language, Style};

const MAX_ENTITY: usize = 32;

fn is_name_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte >= 128
}

fn is_name(byte: u8) -> bool {
    is_name_start(byte) || byte.is_ascii_digit() || matches!(byte, b'-' | b':' | b'.')
}

fn entity_length(rest: &str) -> Option<usize> {
    let body = rest.strip_prefix('&')?;
    let length = body
        .bytes()
        .take(MAX_ENTITY)
        .position(|byte| !byte.is_ascii_alphanumeric() && byte != b'#')?;
    (length > 0 && body.as_bytes()[length] == b';').then_some(length + 2)
}

pub(crate) fn text(cursor: &mut Cursor, language: &Language, index: u16, limit: usize) -> bool {
    let rest = &cursor.text[cursor.pos..limit];
    match rest.as_bytes()[0] {
        b'&' => match entity_length(rest) {
            Some(length) => {
                cursor.advance(cursor.pos + length, Style::Entity);
                true
            }
            None => false,
        },
        b'<' => open_tag(cursor, language, index, rest),
        _ => false,
    }
}

fn open_tag(cursor: &mut Cursor, language: &Language, index: u16, rest: &str) -> bool {
    let closing = rest.as_bytes().get(1) == Some(&b'/');
    let start = if closing { 2 } else { 1 };
    if !rest
        .as_bytes()
        .get(start)
        .is_some_and(|byte| is_name_start(*byte))
        || !cursor.has_room()
    {
        return false;
    }
    let length = rest.as_bytes()[start..]
        .iter()
        .position(|byte| !is_name(*byte))
        .unwrap_or(rest.len() - start);
    let name = &rest[start..start + length];
    let definition = language.definition();
    let same = |other: &String| {
        if definition.case_sensitive {
            other == name
        } else {
            other.eq_ignore_ascii_case(name)
        }
    };
    let embed = definition
        .embedded
        .iter()
        .position(|embed| !embed.tag.is_empty() && same(&embed.tag));
    cursor.advance(cursor.pos + start + length, Style::Tag);
    cursor.stack.push(Frame::Tag(Tag {
        language: index,
        closing,
        fold: !definition.void_tags.iter().any(same),
        embed: embed.map(|embed| embed as u16),
        inner: None,
        names_language: false,
        value: false,
    }));
    true
}

fn language_of(cursor: &mut Cursor, value: &str) -> Option<u16> {
    let value = value.trim().to_ascii_lowercase();
    let name = value.rsplit(['/', '+']).next()?;
    let name = name.strip_prefix("x-").unwrap_or(name);
    if name.is_empty() {
        None
    } else {
        cursor.lexer.resolve(name)
    }
}

fn finish_tag(cursor: &mut Cursor, tag: &Tag) {
    cursor.advance(cursor.pos + 1, Style::Tag);
    cursor.stack.pop();
    if tag.fold {
        cursor.fold(if tag.closing { Fold::Close } else { Fold::Open });
    }
    let Some(embed) = tag.embed.filter(|_| !tag.closing) else {
        return;
    };
    let host = cursor.language(tag.language);
    let definition = &host.definition().embedded[usize::from(embed)];
    let inner = tag
        .inner
        .or_else(|| cursor.lexer.resolve(&definition.language))
        .or_else(|| cursor.lexer.resolve(""));
    let close = if definition.close.is_empty() {
        format!("</{}", definition.tag)
    } else {
        definition.close.clone()
    };
    cursor.push_embed(tag.language, embed, inner.unwrap_or(0), close);
}

pub(crate) fn tag(cursor: &mut Cursor, limit: usize) {
    let Some(Frame::Tag(mut tag)) = cursor.stack.last().cloned() else {
        return;
    };
    let language = cursor.language(tag.language);
    let depth = cursor.stack.len();
    while cursor.pos < limit {
        if cursor.apply_rule(&language, tag.language, limit) {
            if cursor.stack.len() != depth || cursor.relimit {
                tag.value = false;
                cursor.stack[depth - 1] = Frame::Tag(tag);
                return;
            }
            continue;
        }
        let rest = &cursor.text[cursor.pos..limit];
        let byte = rest.as_bytes()[0];
        match byte {
            b'>' => return finish_tag(cursor, &tag),
            b'/' if rest.starts_with("/>") => {
                cursor.advance(cursor.pos + 2, Style::Tag);
                cursor.stack.pop();
                return;
            }
            b'<' => {
                cursor.stack.pop();
                return;
            }
            b'"' | b'\'' => {
                let value = rest[1..].split(char::from(byte)).next().unwrap_or_default();
                if tag.names_language {
                    tag.inner = language_of(cursor, value).or(tag.inner);
                }
                tag.names_language = false;
                tag.value = false;
                cursor.advance(cursor.pos + 1, Style::String);
                let language = tag.language;
                cursor.stack[depth - 1] = Frame::Tag(tag);
                cursor.stack.push(Frame::Quote {
                    language,
                    quote: byte,
                });
                return;
            }
            b'=' => {
                cursor.advance(cursor.pos + 1, Style::Operator);
                tag.value = true;
            }
            b'/' if !tag.value => cursor.advance(cursor.pos + 1, Style::Tag),
            _ if byte.is_ascii_whitespace() => cursor.pos += 1,
            _ => {
                let ends = |c: char| {
                    c.is_ascii_whitespace()
                        || matches!(c, '=' | '>' | '"' | '\'' | '<')
                        || (c == '/' && !tag.value)
                };
                let length = rest.find(ends).unwrap_or(rest.len());
                let word = &rest[..length];
                if tag.value {
                    if tag.names_language {
                        tag.inner = language_of(cursor, word).or(tag.inner);
                    }
                    cursor.advance(cursor.pos + length, Style::String);
                } else {
                    cursor.advance(cursor.pos + length, Style::Attribute);
                }
                let is_attribute = !tag.value;
                tag.names_language = is_attribute
                    && tag.embed.is_some()
                    && (word.eq_ignore_ascii_case("lang") || word.eq_ignore_ascii_case("type"));
                tag.value = false;
            }
        }
    }
    cursor.stack[depth - 1] = Frame::Tag(tag);
}

pub(crate) fn quoted(cursor: &mut Cursor, index: u16, quote: u8, limit: usize) {
    let language = cursor.language(index);
    let depth = cursor.stack.len();
    while cursor.pos < limit {
        if cursor.apply_rule(&language, index, limit) {
            if cursor.stack.len() != depth || cursor.relimit {
                return;
            }
            continue;
        }
        let rest = &cursor.text[cursor.pos..limit];
        let first = rest.as_bytes()[0];
        if first == quote {
            cursor.advance(cursor.pos + 1, Style::String);
            cursor.stack.pop();
            return;
        }
        if first == b'&'
            && let Some(length) = entity_length(rest)
        {
            cursor.advance(cursor.pos + length, Style::Entity);
            continue;
        }
        let length = rest.chars().next().map_or(1, char::len_utf8);
        cursor.advance(cursor.pos + length, Style::String);
    }
}
