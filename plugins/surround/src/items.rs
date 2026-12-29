use crate::shared::{self, string_end};

#[derive(Debug, PartialEq)]
pub struct Item<'a> {
    pub text: &'a str,
    pub note: &'a str,
}

pub struct Items<'a> {
    pub list: Vec<Item<'a>>,
    pub separator: char,
    pub trailing: bool,
    pub comments: bool,
}

fn is_plain(c: char) -> bool {
    !c.is_ascii() || shared::is_plain(c as u8)
}

fn next_mark(text: &str, at: usize) -> usize {
    shared::skip(text.as_bytes(), at, shared::is_plain)
}

fn line_end(text: &str, at: usize) -> usize {
    text[at..].find(['\n', '\r']).map_or(text.len(), |offset| at + offset)
}

fn line_comment(text: &str, at: usize) -> bool {
    let rest = &text[at..];
    let before = text[..at].chars().next_back();
    let free = before.is_none_or(char::is_whitespace);
    rest.starts_with("//") && before != Some(':') || free && (rest.starts_with("# ") || rest.starts_with("-- "))
}

fn angle_end(text: &str, at: usize) -> Option<usize> {
    if !text[..at].ends_with(|c: char| c.is_alphanumeric() || c == ':') {
        return None;
    }
    let mut depth = 0;
    for (offset, c) in text[at..].char_indices().take(400) {
        match c {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at + offset + 1);
                }
            }
            c if c.is_alphanumeric() => {}
            ',' | ' ' | '_' | '&' | '\'' | ':' | '[' | ']' | '*' | '?' | '.' => {}
            _ => return None,
        }
    }
    None
}

fn skip(text: &str, at: usize) -> Option<(usize, bool)> {
    match text.as_bytes()[at] {
        b'"' | b'\'' | b'`' => string_end(text, at).map(|end| (end, false)),
        b'<' => angle_end(text, at).map(|end| (end, false)),
        b'/' if text[at..].starts_with("/*") => text[at + 2..].find("*/").map(|offset| (at + 2 + offset + 2, false)),
        b'/' | b'#' | b'-' if line_comment(text, at) => Some((line_end(text, at), true)),
        _ => None,
    }
}

pub fn parse(text: &str, braces: bool) -> Items<'_> {
    let mut comments = false;
    let mut cut = |separator: char| {
        let mut list = Vec::new();
        let (mut start, mut at, mut depth) = (0, 0, 0usize);
        while let Some(c) = text[at..].chars().next() {
            if is_plain(c) {
                at = next_mark(text, at);
                continue;
            }
            if let Some((end, comment)) = skip(text, at) {
                comments |= comment;
                at = end;
                continue;
            }
            at += c.len_utf8();
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                c if c == separator && depth == 0 => {
                    let content = text[start..at - 1].trim();
                    let after = at + text[at..].len() - text[at..].trim_start_matches([' ', '\t']).len();
                    let noted = after < text.len() && line_comment(text, after);
                    let end = if noted { line_end(text, after) } else { at };
                    comments |= noted;
                    list.push(Item {
                        text: content,
                        note: if noted { &text[after..end] } else { "" },
                    });
                    (start, at) = (end, end);
                }
                _ => {}
            }
        }
        (list, text[start..].trim())
    };
    let (mut separator, mut parts) = (',', cut(','));
    if parts.0.is_empty() && braces {
        let other = cut(';');
        if !other.0.is_empty() {
            (separator, parts) = (';', other);
        }
    }
    let (mut list, last) = parts;
    let trailing = last.is_empty() && !list.is_empty();
    if !last.is_empty() {
        list.push(Item { text: last, note: "" });
    }
    Items {
        list,
        separator,
        trailing,
        comments,
    }
}

pub fn split(content: &str, braces: bool, base: &str, unit: &str, comma: bool) -> String {
    let items = parse(content, braces);
    if items.list.is_empty() {
        return content.trim().to_owned();
    }
    let mut out = String::from("\n");
    let count = items.list.len();
    for (index, item) in items.list.iter().enumerate() {
        let last = index + 1 == count;
        let commented = item
            .text
            .lines()
            .next_back()
            .is_some_and(|line| (0..line.len()).any(|at| line.is_char_boundary(at) && line_comment(line, at)));
        out.extend([base, unit, item.text]);
        if !last || items.trailing || comma && !commented {
            out.push(items.separator);
        }
        if !item.note.is_empty() {
            out.extend([" ", item.note]);
        }
        out.push('\n');
    }
    out + base
}

fn flatten(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        if is_plain(c) {
            let end = next_mark(text, at);
            out.push_str(&text[at..end]);
            at = end;
        } else if let Some((end, _)) = skip(text, at) {
            out.push_str(&text[at..end]);
            at = end;
        } else if matches!(c, '\n' | '\r') {
            out.truncate(out.trim_end().len());
            at = text.len() - text[at..].trim_start().len();
            let next = text[at..].chars().next();
            if matches!(next, Some(']' | '}')) && out.ends_with(',') {
                out.pop();
            }
            if !out.ends_with(['(', '[']) && !matches!(next, Some(')' | ']')) {
                out.push(' ');
            }
        } else {
            out.push(c);
            at += c.len_utf8();
        }
    }
    out
}

pub fn join(content: &str, open: char) -> Option<String> {
    let items = parse(content, open == '{');
    if items.comments {
        return None;
    }
    let texts: Vec<String> = items.list.iter().map(|item| flatten(item.text)).collect();
    let mut out = texts.join(&format!("{} ", items.separator));
    if items.trailing && (items.separator == ';' || open == '(' && texts.len() == 1) {
        out.push(items.separator);
    }
    Some(if open == '{' && !out.is_empty() {
        format!(" {out} ")
    } else {
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_top_level_items() {
        assert_eq!(
            split("a, f(b, c), \"x, y\", Map<K, V>", false, "  ", "\t", true),
            "\n  \ta,\n  \tf(b, c),\n  \t\"x, y\",\n  \tMap<K, V>,\n  "
        );
        assert_eq!(split("\n  a,\n  b,\n", false, "", "  ", false), "\n  a,\n  b,\n");
        assert_eq!(split(" x = 1; y() ", true, "", "  ", false), "\n  x = 1;\n  y()\n");
        assert_eq!(
            split("a, // one, two\nb // last", false, "", " ", true),
            "\n a, // one, two\n b // last\n"
        );
        assert_eq!(split("  ", false, "", " ", true), "");
        assert_eq!(split("a < b, c > d", false, "", " ", false), "\n a < b,\n c > d\n");
    }

    #[test]
    fn joins_lines() {
        assert_eq!(
            join("\n  a,\n  [\n    b,\n    c,\n  ],\n", '['),
            Some("a, [b, c]".into())
        );
        assert_eq!(join("\n  a: 1,\n  b: \"x\"\n", '{'), Some(" a: 1, b: \"x\" ".into()));
        assert_eq!(join("\n a,\n", '('), Some("a,".into()));
        assert_eq!(join("a; b;", '{'), Some(" a; b; ".into()));
        assert_eq!(join("a, // x\n b", '('), None);
        assert_eq!(join("", '{'), Some(String::new()));
        assert_eq!(join("\"http://é\",\r\n b", '('), Some("\"http://é\", b".into()));
    }
}
