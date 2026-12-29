use crate::value::{Fault, Fields, MAX_DEPTH, MAX_NODES, Problem, Value, decimal, fail};

struct Parser<'a> {
    text: &'a str,
    at: usize,
    count: usize,
}

type Step<T> = Result<T, Problem>;

pub fn parse(text: &str) -> Step<Value> {
    let mut parser = Parser { text, at: 0, count: 0 };
    let mut values = Vec::new();
    parser.blank()?;
    while parser.at < text.len() || values.is_empty() {
        values.push(parser.value(0)?);
        let end = parser.at;
        parser.blank()?;
        if parser.at < text.len() && !text[end..parser.at].contains(['\n', '\r']) {
            return fail(parser.at, Fault::Invalid);
        }
    }
    Ok(if values.len() == 1 {
        values.remove(0)
    } else {
        Value::List(values)
    })
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn blank(&mut self) -> Step<()> {
        while let Some(byte) = self.peek() {
            if matches!(byte, b' ' | b'\n' | b'\t' | b'\r') {
                self.at += 1;
            } else if !matches!(byte, b'/' | 0xef) || !self.comment()? {
                break;
            }
        }
        Ok(())
    }

    #[inline(never)]
    fn comment(&mut self) -> Step<bool> {
        let rest = self.rest();
        self.at += if rest.starts_with("//") {
            rest.find(['\n', '\r']).unwrap_or(rest.len())
        } else if let Some(body) = rest.strip_prefix("/*") {
            match body.find("*/") {
                Some(length) => length + 4,
                None => return fail(self.at, Fault::Invalid),
            }
        } else if rest.starts_with('\u{feff}') {
            3
        } else {
            return Ok(false);
        };
        Ok(true)
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        self.at += usize::from(found);
        found
    }

    fn value(&mut self, depth: usize) -> Step<Value> {
        self.count += 1;
        if depth > MAX_DEPTH || self.count > MAX_NODES {
            return fail(self.at, Fault::Complex);
        }
        match self.peek() {
            Some(b'{') => self.table(depth),
            Some(b'[') => self.list(depth),
            Some(b'"') => self.string().map(Value::Text),
            _ => self.word(),
        }
    }

    fn word(&mut self) -> Step<Value> {
        let start = self.at;
        let rest = self.rest();
        let ends = |c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        let word = &rest[..rest.find(ends).unwrap_or(rest.len())];
        let value = match word {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            "null" => Value::Null,
            _ if word.starts_with(['+', '.']) || word.ends_with('.') => return fail(start, Fault::Invalid),
            _ => match decimal(word) {
                Some(number) => Value::Number(number),
                None => return fail(start, Fault::Invalid),
            },
        };
        self.at += word.len();
        Ok(value)
    }

    fn list(&mut self, depth: usize) -> Step<Value> {
        self.at += 1;
        let mut items = Vec::new();
        loop {
            self.blank()?;
            if self.eat(b']') {
                return Ok(Value::List(items));
            }
            items.push(self.value(depth + 1)?);
            self.blank()?;
            if !self.eat(b',') && self.peek() != Some(b']') {
                return fail(self.at, Fault::Invalid);
            }
        }
    }

    fn table(&mut self, depth: usize) -> Step<Value> {
        self.at += 1;
        let mut fields = Fields::default();
        loop {
            self.blank()?;
            if self.eat(b'}') {
                return Ok(Value::Table(fields.list));
            }
            let start = self.at;
            if self.peek() != Some(b'"') {
                return fail(start, Fault::Invalid);
            }
            let key = self.string()?;
            if fields.has(&key) {
                return fail(start, Fault::Repeated(key));
            }
            self.blank()?;
            if !self.eat(b':') {
                return fail(self.at, Fault::Invalid);
            }
            self.blank()?;
            let value = self.value(depth + 1)?;
            fields.push(key, value);
            self.blank()?;
            if !self.eat(b',') && self.peek() != Some(b'}') {
                return fail(self.at, Fault::Invalid);
            }
        }
    }

    fn code(&mut self) -> Option<u16> {
        let digits = self.rest().get(..4)?;
        let code = u16::from_str_radix(digits, 16)
            .ok()
            .filter(|_| !digits.starts_with('+'))?;
        self.at += 4;
        Some(code)
    }

    fn string(&mut self) -> Step<String> {
        let start = self.at;
        let mut plain = start + 1;
        let mut out = String::new();
        self.at = plain;
        while let Some(byte) = self.peek() {
            if byte >= b' ' && byte != b'"' && byte != b'\\' {
                self.at += 1;
                continue;
            }
            out.push_str(&self.text[plain..self.at]);
            if byte == b'"' {
                self.at += 1;
                return Ok(out);
            }
            if byte != b'\\' {
                return fail(self.at, Fault::Invalid);
            }
            self.escape(&mut out)?;
            plain = self.at;
        }
        fail(start, Fault::Invalid)
    }

    #[inline(never)]
    fn escape(&mut self, out: &mut String) -> Step<()> {
        let place = self.at;
        self.at += 2;
        out.push(match self.text.as_bytes().get(place + 1) {
            Some(c @ (b'"' | b'\\' | b'/')) => char::from(*c),
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(b'u') => {
                let Some(first) = self.code() else {
                    return fail(place, Fault::Invalid);
                };
                let mut units = vec![first];
                if (0xd800..0xdc00).contains(&first) && self.rest().starts_with("\\u") {
                    let back = self.at;
                    self.at += 2;
                    match self.code() {
                        Some(second) if (0xdc00..0xe000).contains(&second) => units.push(second),
                        _ => self.at = back,
                    }
                }
                out.push_str(&String::from_utf16_lossy(&units));
                return Ok(());
            }
            _ => return fail(place, Fault::Invalid),
        });
        Ok(())
    }
}

pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    quote_to(&mut out, text);
    out
}

fn quote_to(out: &mut String, text: &str) {
    out.push('"');
    if text.bytes().all(|b| b >= b' ' && !matches!(b, b'"' | b'\\' | 0x7f)) {
        out.push_str(text);
    } else {
        escape_to(out, text);
    }
    out.push('"');
}

#[inline(never)]
fn escape_to(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' || c == '\u{7f}' => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
}

pub fn write(value: &Value, unit: &str) -> String {
    let mut out = String::new();
    put(&mut out, value, unit, 0);
    out.push('\n');
    out
}

fn line(out: &mut String, unit: &str, depth: usize) {
    out.push('\n');
    (0..depth).for_each(|_| out.push_str(unit));
}

fn put(out: &mut String, value: &Value, unit: &str, depth: usize) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Value::Number(number) => out.push_str(number),
        Value::Special(number) => out.push_str(&quote(&number.to_string())),
        Value::Text(text) | Value::Date(text) => quote_to(out, text),
        Value::List(items) if items.is_empty() => out.push_str("[]"),
        Value::Table(fields) if fields.is_empty() => out.push_str("{}"),
        Value::List(items) => {
            for (index, item) in items.iter().enumerate() {
                out.push(if index == 0 { '[' } else { ',' });
                line(out, unit, depth + 1);
                put(out, item, unit, depth + 1);
            }
            line(out, unit, depth);
            out.push(']');
        }
        Value::Table(fields) => {
            for (index, (key, value)) in fields.iter().enumerate() {
                out.push(if index == 0 { '{' } else { ',' });
                line(out, unit, depth + 1);
                quote_to(out, key);
                out.push_str(": ");
                put(out, value, unit, depth + 1);
            }
            line(out, unit, depth);
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let text = "{\n  \"z\": 12345678901234567890123,\n  \"a\": [\n    1.50,\n    null,\n    true\n  ],\n  \
                    \"è\\n\": {},\n  \"l\": []\n}\n";
        assert_eq!(write(&parse(text).unwrap(), "  "), text);
        let relaxed = "// c\n{\"a\": [1, 2,], /* x */ \"b\": \"\\u00e8\\ud83d\\ude00\\ud83d\",}";
        assert_eq!(
            write(&parse(relaxed).unwrap(), "").replace('\n', ""),
            "{\"a\": [1,2],\"b\": \"è😀\u{fffd}\"}"
        );
        assert_eq!(
            parse("1\n2").unwrap(),
            Value::List(vec![Value::Number("1".into()), Value::Number("2".into())])
        );
    }

    #[test]
    fn reports_problems() {
        assert_eq!(parse("{\"a\":1,\"a\":2}"), fail(7, Fault::Repeated("a".into())));
        for (text, at) in [
            ("", 0),
            ("{", 1),
            ("[1 2]", 3),
            ("[1", 2),
            ("\"a", 0),
            ("[01]", 1),
            ("{} {}", 3),
            ("[tru]", 1),
        ] {
            assert_eq!(parse(text), fail(at, Fault::Invalid), "{text}");
        }
        assert_eq!(parse(&"[".repeat(5000)).unwrap_err().fault, Fault::Complex);
        for text in ["\"\\", "\"\\u12", "\"\\è\"", "/*", "/"] {
            assert!(parse(text).is_err());
        }
    }
}
