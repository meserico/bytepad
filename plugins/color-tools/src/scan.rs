use crate::color::{Color, Format, parse_call, parse_hex, parse_name};
use std::ops::Range;

pub struct Found {
    pub range: Range<usize>,
    pub color: Color,
    pub format: Format,
}

const REACH: usize = 200;

pub fn is_style(language: &str) -> bool {
    matches!(language, "css" | "scss" | "sass" | "less" | "stylus")
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-') || byte >= 0x80
}

fn before(bytes: &[u8], at: usize) -> Option<u8> {
    let near = bytes[at.saturating_sub(REACH)..at].iter().rev();
    near.copied().find(|b| !matches!(b, b' ' | b'\t'))
}

fn after(bytes: &[u8], at: usize) -> Option<u8> {
    let near = bytes[at..].iter().take(REACH);
    near.copied().find(|b| !matches!(b, b' ' | b'\t'))
}

fn is_selector(bytes: &[u8], at: usize) -> bool {
    let near = bytes[at..].iter().take(REACH);
    near.copied().find(|b| matches!(b, b'{' | b'}' | b';')) == Some(b'{')
}

fn is_value(bytes: &[u8], at: usize) -> bool {
    let near = bytes[at.saturating_sub(REACH)..at].iter().rev();
    near.copied().find(|b| matches!(b, b'{' | b'}' | b';' | b':' | b'\n')) == Some(b':')
}

fn is_assigned(bytes: &[u8], range: &Range<usize>) -> bool {
    let quote = range
        .start
        .checked_sub(1)
        .map(|i| bytes[i])
        .filter(|b| matches!(b, b'"' | b'\''));
    let closed = quote.is_some() && bytes.get(range.end).copied() == quote;
    let lead = before(bytes, range.start - usize::from(quote.is_some()));
    if closed {
        return matches!(lead, Some(b':' | b'='));
    }
    quote.is_none()
        && lead == Some(b':')
        && matches!(
            after(bytes, range.end),
            None | Some(b'\n' | b'\r' | b';' | b',' | b'"' | b'\'' | b'}')
        )
}

fn accepts_hex(bytes: &[u8], range: &Range<usize>, style: bool) -> bool {
    let digits = &bytes[range.start + 1..range.end];
    if style {
        return !is_selector(bytes, range.end);
    }
    let numbers = digits.iter().filter(|b| b.is_ascii_digit()).count();
    let clear = digits.len() >= 6 && numbers > 0 && numbers < digits.len();
    clear
        || matches!(
            before(bytes, range.start),
            Some(b':' | b'=' | b'"' | b'\'' | b'(' | b'>' | b'`')
        )
}

pub fn scan(text: &str, language: &str, limit: usize) -> Vec<Found> {
    let style = is_style(language);
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while found.len() < limit {
        let rest = bytes.get(at..).unwrap_or_default();
        let Some(offset) = rest.iter().position(|b| is_word(*b) || *b == b'#') else {
            break;
        };
        at += offset;
        let previous = at.checked_sub(1).map(|i| bytes[i]);
        if bytes[at] == b'#' {
            let length = bytes[at + 1..].iter().take_while(|b| b.is_ascii_hexdigit()).count();
            let range = at..at + 1 + length;
            at = range.end;
            let free = !previous.is_some_and(|b| is_word(b) || matches!(b, b'&' | b'#' | b'/'))
                && !bytes.get(range.end).is_some_and(|b| is_word(*b));
            if free
                && let Some(color) = parse_hex(&text[range.start + 1..range.end])
                && accepts_hex(bytes, &range, style)
            {
                let capitals = text[range.clone()].bytes().any(|b| b.is_ascii_uppercase());
                found.push(Found {
                    range,
                    color,
                    format: Format::Hex { capitals },
                });
            }
            continue;
        }
        let end = at + bytes[at..].iter().take_while(|b| is_word(**b)).count();
        let word = at..end;
        at = end;
        if !bytes[word.start].is_ascii_alphabetic() || !(3..=20).contains(&word.len()) {
            continue;
        }
        let called = bytes.get(end) == Some(&b'(');
        if !called
            && !(if style {
                is_value(bytes, word.start)
            } else {
                is_assigned(bytes, &word)
            })
        {
            continue;
        }
        let name = &text[word.clone()];
        if called {
            let format = match name.to_ascii_lowercase().as_str() {
                "rgb" | "rgba" => Format::Rgb,
                "hsl" | "hsla" => Format::Hsl,
                "hwb" => Format::Hwb,
                _ => continue,
            };
            let close = bytes[end..].iter().take(REACH).position(|b| *b == b')');
            if let Some(close) = close
                && let Some(color) = parse_call(name, &text[end + 1..end + close])
            {
                at = end + close + 1;
                found.push(Found {
                    range: word.start..at,
                    color,
                    format,
                });
            }
            continue;
        }
        if previous.is_some_and(|b| matches!(b, b'.' | b'#' | b'$' | b'@' | b'&')) || bytes.get(end) == Some(&b'.') {
            continue;
        }
        if let Some(color) = parse_name(name)
            && !(style && (is_selector(bytes, end) || after(bytes, end) == Some(b':')))
        {
            found.push(Found {
                range: word,
                color,
                format: Format::Name,
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list<'a>(text: &'a str, language: &str) -> Vec<&'a str> {
        scan(text, language, 100)
            .into_iter()
            .map(|found| &text[found.range])
            .collect()
    }

    #[test]
    fn finds_colors_in_styles() {
        let css =
            "#add, .red { color: Red; border: 1px solid #ABC; --x: rgb(1 2 3 / 50%) }\na:hover #bad { fill:#fff }";
        assert_eq!(list(css, "css"), ["Red", "#ABC", "rgb(1 2 3 / 50%)", "#fff"]);
        assert_eq!(list("p { red: tan; background: url(a.red) $red }", "scss"), ["tan"]);
        assert_eq!(
            list("$a: #123;\n$b: hsla(1, 2%, 3%, .5)", "scss"),
            ["#123", "hsla(1, 2%, 3%, .5)"]
        );
    }

    #[test]
    fn avoids_false_positives_elsewhere() {
        assert!(
            list(
                "#include <a>\n#define X\nfixes #123, #456789 and #facade &#123; a#fff",
                "cpp"
            )
            .is_empty()
        );
        assert!(list("The red fox is tan. Note: red wine\nx = red", "text").is_empty());
        assert!(list("trgb(1,2,3) rgb(a, b, c) rgb(", "rust").is_empty());
        assert_eq!(list("{\"color\": \"red\", \"b\": \"#123\"}", "json"), ["red", "#123"]);
        assert_eq!(
            list("<p style=\"color: red\" fill=\"tan\">#fff</p>", "html"),
            ["red", "tan", "#fff"]
        );
        assert_eq!(list("è #1a2b3c àred: blue", "yaml"), ["#1a2b3c", "blue"]);
        for odd in ["", "#", "#é", "rgb(é", "é", "red", ":red", "\"red"] {
            list(odd, "text");
            list(odd, "css");
        }
    }
}
