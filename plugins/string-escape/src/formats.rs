#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Json,
    JavaScript,
    C,
    CSharp,
    Java,
    Python,
    Sql,
    Xml,
    Csv,
    Regex,
    Shell,
}

pub const FORMATS: [(Format, &str); 11] = [
    (Format::Json, "JSON"),
    (Format::JavaScript, "JavaScript"),
    (Format::C, "C, C++"),
    (Format::CSharp, "C#"),
    (Format::Java, "Java"),
    (Format::Python, "Python"),
    (Format::Sql, "SQL"),
    (Format::Xml, "XML, HTML"),
    (Format::Csv, "CSV"),
    (Format::Regex, ""),
    (Format::Shell, "Shell"),
];

impl Format {
    fn quote(self) -> Option<char> {
        match self {
            Self::Json | Self::JavaScript | Self::C | Self::CSharp | Self::Java | Self::Python | Self::Xml => Some('"'),
            Self::Sql => Some('\''),
            Self::Csv | Self::Regex | Self::Shell => None,
        }
    }
}

pub fn escape(text: &str, format: Format, quotes: bool) -> String {
    let body = match format {
        Format::Sql => text.replace('\'', "''"),
        Format::Xml => markup(text),
        Format::Csv => {
            let special = text.contains([',', ';', '\t', '"', '\n', '\r']) || text.trim() != text;
            return if special || quotes {
                format!("\"{}\"", text.replace('"', "\"\""))
            } else {
                text.to_owned()
            };
        }
        Format::Regex => {
            let mut result = String::with_capacity(text.len());
            for c in text.chars() {
                match c {
                    '\n' => result.push_str("\\n"),
                    '\r' => result.push_str("\\r"),
                    '\t' => result.push_str("\\t"),
                    _ => {
                        if "\\^$.|?*+()[]{}/-#".contains(c) {
                            result.push('\\');
                        }
                        result.push(c);
                    }
                }
            }
            result
        }
        Format::Shell => {
            let plain = |c: char| c.is_ascii_alphanumeric() || "_-./:=@%+,".contains(c);
            return if !quotes && !text.is_empty() && text.chars().all(plain) {
                text.to_owned()
            } else {
                format!("'{}'", text.replace('\'', "'\\''"))
            };
        }
        _ => code(text, format),
    };
    match format.quote().filter(|_| quotes) {
        Some(quote) => format!("{quote}{body}{quote}"),
        None => body,
    }
}

fn markup(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => result.push_str("&amp;"),
            '<' => result.push_str("&lt;"),
            '>' => result.push_str("&gt;"),
            '"' => result.push_str("&quot;"),
            '\'' => result.push_str("&#39;"),
            '\n' => result.push_str("&#10;"),
            '\r' => result.push_str("&#13;"),
            '\t' => result.push_str("&#9;"),
            _ => result.push(c),
        }
    }
    result
}

fn code(text: &str, format: Format) -> String {
    let mut result = String::with_capacity(text.len() + text.len() / 8);
    for c in text.chars() {
        let short = match c {
            '\\' => "\\\\",
            '"' => "\\\"",
            '\'' if matches!(format, Format::JavaScript | Format::Python) => "\\'",
            '\n' => "\\n",
            '\r' => "\\r",
            '\t' => "\\t",
            '\u{8}' => "\\b",
            '\u{c}' => "\\f",
            '\u{2028}' if matches!(format, Format::JavaScript | Format::Json) => "\\u2028",
            '\u{2029}' if matches!(format, Format::JavaScript | Format::Json) => "\\u2029",
            _ => "",
        };
        if !short.is_empty() {
            result.push_str(short);
        } else if c.is_ascii_control() {
            result.push_str(&match format {
                Format::C => format!("\\{:03o}", u32::from(c)),
                Format::JavaScript | Format::Python => format!("\\x{:02x}", u32::from(c)),
                _ => format!("\\u{:04x}", u32::from(c)),
            });
        } else {
            result.push(c);
        }
    }
    result
}

fn unquote(text: &str, quotes: &[char]) -> Option<String> {
    let first = text.chars().next().filter(|c| quotes.contains(c))?;
    let inner = text[first.len_utf8()..].strip_suffix(first)?;
    Some(inner.to_owned())
}

pub fn unescape(text: &str, format: Format, quotes: bool) -> String {
    let marks: &[char] = match format {
        Format::JavaScript => &['"', '\'', '`'],
        Format::Python | Format::Sql | Format::Xml => &['"', '\''],
        _ => &['"'],
    };
    let bare = if quotes && !matches!(format, Format::Csv | Format::Regex | Format::Shell) {
        unquote(text.trim(), marks)
    } else {
        None
    };
    let text = bare.as_deref().unwrap_or(text);
    match format {
        Format::Sql => text.replace("''", "'"),
        Format::Csv => match unquote(text, &['"']) {
            Some(inner) => inner.replace("\"\"", "\""),
            None => text.to_owned(),
        },
        Format::Xml => entities(text),
        Format::Shell => shell(text),
        Format::Regex => regex(text),
        _ => decode(text, format),
    }
}

fn entities(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        result.push_str(&rest[..at]);
        rest = &rest[at..];
        let found = rest.find(';').filter(|end| *end < 12).and_then(|end| {
            let name = &rest[1..end];
            let c = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => '\u{a0}',
                _ => {
                    let number = name.strip_prefix('#')?;
                    let value = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16),
                        None => number.parse(),
                    };
                    char::from_u32(value.ok()?)?
                }
            };
            Some((c, end))
        });
        match found {
            Some((c, end)) => {
                result.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                result.push('&');
                rest = &rest[1..];
            }
        }
    }
    result.push_str(rest);
    result
}

fn regex(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            result.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => result.push('\n'),
            Some('r') => result.push('\r'),
            Some('t') => result.push('\t'),
            Some(c) if c.is_ascii_alphanumeric() => result.extend(['\\', c]),
            Some(c) => result.push(c),
            None => result.push('\\'),
        }
    }
    result
}

fn shell(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut quote = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (None, '\'' | '"') => quote = Some(c),
            (Some(open), _) if c == open => quote = None,
            (None, '\\') => match chars.next() {
                Some('\n') => {}
                next => result.push(next.unwrap_or('\\')),
            },
            (Some('"'), '\\') if chars.peek().is_some_and(|c| "\"\\$`".contains(*c)) => result.extend(chars.next()),
            _ => result.push(c),
        }
    }
    result
}

fn digits(rest: &str, radix: u32, least: usize, most: usize) -> Option<(u32, usize)> {
    let count = rest.chars().take(most).take_while(|c| c.is_digit(radix)).count();
    (count >= least).then(|| Some((u32::from_str_radix(&rest[..count], radix).ok()?, count)))?
}

fn unit(rest: &str) -> Option<(u32, usize)> {
    digits(rest.strip_prefix('u')?, 16, 4, 4).map(|(value, count)| (value, count + 1))
}

fn wide(rest: &str) -> Option<(char, usize)> {
    let (high, length) = unit(rest)?;
    if (0xd800..0xdc00).contains(&high) {
        let (low, more) = unit(rest.get(length..)?.strip_prefix('\\')?)?;
        let low = low.checked_sub(0xdc00).filter(|low| *low < 0x400)?;
        let c = char::from_u32(0x10000 + ((high - 0xd800) << 10) + low)?;
        return Some((c, length + 1 + more));
    }
    Some((char::from_u32(high)?, length))
}

fn special(rest: &str, format: Format) -> Option<(char, usize)> {
    let next = rest.chars().next()?;
    let character = |(value, count): (u32, usize), lead: usize| Some((char::from_u32(value)?, count + lead));
    let c = match next {
        '\\' | '"' | '/' if format == Format::Json => next,
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'b' => '\u{8}',
        'f' => '\u{c}',
        'u' if format == Format::JavaScript && rest.starts_with("u{") => {
            let end = rest.find('}')?;
            let (value, count) = digits(&rest[2..end], 16, 1, 6)?;
            return (count + 2 == end).then(|| Some((char::from_u32(value)?, end + 1)))?;
        }
        'u' => return wide(rest),
        _ if format == Format::Json => return None,
        '\\' | '"' | '\'' => next,
        '\n' if format != Format::CSharp && format != Format::Java => return Some(('\u{fffe}', 1)),
        'v' if format != Format::Java => '\u{b}',
        'a' if !matches!(format, Format::Java | Format::JavaScript) => '\u{7}',
        'x' if matches!(format, Format::JavaScript | Format::Python) => {
            return character(digits(&rest[1..], 16, 2, 2)?, 1);
        }
        'x' if format == Format::CSharp => return character(digits(&rest[1..], 16, 1, 4)?, 1),
        'U' if format != Format::Java && format != Format::JavaScript => {
            return character(digits(&rest[1..], 16, 8, 8)?, 1);
        }
        '?' if format == Format::C => next,
        '`' | '$' | '/' if format == Format::JavaScript => next,
        '0'..='7' if format != Format::CSharp => return character(digits(rest, 8, 1, 3)?, 0),
        '0' => '\0',
        _ => return None,
    };
    Some((c, next.len_utf8()))
}

fn byte(rest: &str) -> Option<(u8, usize)> {
    let (value, count) = match rest.strip_prefix('x') {
        Some(hex) => digits(hex, 16, 1, 2).map(|(value, count)| (value, count + 1))?,
        None => digits(rest, 8, 1, 3)?,
    };
    Some((u8::try_from(value).ok()?, count))
}

fn decode(text: &str, format: Format) -> String {
    let mut result = String::with_capacity(text.len());
    let mut bytes = Vec::new();
    let mut rest = text;
    let flush = |bytes: &mut Vec<u8>, result: &mut String| {
        if bytes.is_empty() {
            return;
        }
        match std::str::from_utf8(bytes) {
            Ok(text) => result.push_str(text),
            Err(_) => result.extend(bytes.iter().map(|byte| char::from(*byte))),
        }
        bytes.clear();
    };
    while let Some(c) = rest.chars().next() {
        if c == '\\'
            && format == Format::C
            && let Some((value, length)) = byte(&rest[1..])
        {
            bytes.push(value);
            rest = &rest[1 + length..];
            continue;
        }
        flush(&mut bytes, &mut result);
        if c != '\\' {
            let end = rest.find('\\').unwrap_or(rest.len());
            result.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        match special(&rest[1..], format) {
            Some((c, length)) => {
                if c != '\u{fffe}' {
                    result.push(c);
                }
                rest = &rest[1 + length..];
            }
            None if rest[1..].starts_with('\\') => {
                result.push_str("\\\\");
                rest = &rest[2..];
            }
            None => {
                result.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    flush(&mut bytes, &mut result);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let texts = [
            "",
            "plain",
            "a\"b'c\\n\r\n\t\u{1}\u{2028}é😀&<>&amp;",
            "C:\\new\\x41 $x `y` #1",
            "''",
            "1\u{1}1",
            " a,b; ",
            "\"q\"",
        ];
        for (format, _) in FORMATS {
            for text in texts {
                for quotes in [false, true] {
                    if quotes || text != "\"q\"" {
                        let escaped = escape(text, format, quotes);
                        assert_eq!(unescape(&escaped, format, quotes), text, "{format:?} {escaped}");
                    }
                }
            }
        }
    }

    #[test]
    fn known_results() {
        assert_eq!(escape("a\"\n", Format::Json, true), "\"a\\\"\\n\"");
        assert_eq!(escape("it's", Format::Sql, true), "'it''s'");
        assert_eq!(escape("it's", Format::Shell, false), "'it'\\''s'");
        assert_eq!(escape("a.b", Format::Regex, false), "a\\.b");
        assert_eq!(escape("a,b", Format::Csv, false), "\"a,b\"");
        assert_eq!(escape("a", Format::Csv, false), "a");
    }

    #[test]
    fn decodes_every_notation() {
        assert_eq!(
            unescape("\\u00e9\\ud83d\\ude00\\ud83d", Format::Json, false),
            "é😀\\ud83d"
        );
        assert_eq!(unescape("\\xC3\\xA9\\101\\xE9", Format::C, false), "Ã©Aé");
        assert_eq!(unescape("\\xC3\\xA9\\101", Format::C, false), "éA");
        assert_eq!(unescape("\\u{1F600}\\x41\\q", Format::JavaScript, false), "😀A\\q");
        assert_eq!(
            unescape("\\N{DOT}\\U0001F600\\\nx", Format::Python, false),
            "\\N{DOT}😀x"
        );
        assert_eq!(unescape("a\\ b\"c\\$d\"'\\e'", Format::Shell, false), "a bc$d\\e");
        assert_eq!(unescape("\\d\\.", Format::Regex, false), "\\d.");
        for (format, _) in FORMATS {
            for text in [
                "\\",
                "\\u",
                "\\u12",
                "\\x",
                "\\é",
                "&#;",
                "&#x110000;",
                "&é;",
                "\"",
                "'",
                "\\ud83d\\",
                "\\u{",
                "\\u{é}",
            ] {
                unescape(text, format, true);
            }
        }
    }
}
