use crate::{
    json::quote,
    value::{Fault, Fields, MAX_DEPTH, MAX_NODES, Problem, Value, decimal, fail, radix},
};
use std::collections::HashMap;
use yaml_rust2::{
    Event,
    parser::{Parser, Tag},
    scanner::{Marker, TScalarStyle},
};

const COST_PER_BYTE: u64 = 1250;
const COST_PER_EVENT: u64 = 17_000;
const MAX_COST: u64 = 4_300_000_000;

enum Holder {
    List(Vec<Value>),
    Table {
        fields: Fields,
        key: Option<(String, usize)>,
        merged: Vec<(usize, Value)>,
    },
}

struct Builder<'a> {
    text: &'a str,
    offsets: Vec<usize>,
    open: Vec<(Holder, usize)>,
    anchors: HashMap<usize, Value>,
    documents: Vec<Value>,
    nodes: usize,
}

pub fn parse(text: &str) -> Result<Value, Problem> {
    let mut builder = Builder {
        text,
        offsets: Vec::new(),
        open: Vec::new(),
        anchors: HashMap::new(),
        documents: Vec::new(),
        nodes: 0,
    };
    let mut parser = Parser::new_from_str(text);
    let mut cost = text.len() as u64 * COST_PER_BYTE;
    loop {
        cost += COST_PER_EVENT;
        if cost > MAX_COST {
            return fail(0, Fault::Complex);
        }
        let (event, mark) = parser.next_token().map_err(|error| Problem {
            at: builder.offset(error.marker()),
            fault: Fault::Invalid,
        })?;
        if matches!(event, Event::StreamEnd) {
            break;
        }
        builder.event(event, &mark)?;
    }
    let mut documents = builder.documents;
    Ok(match documents.len() {
        0 => Value::Null,
        1 => documents.remove(0),
        _ => Value::List(documents),
    })
}

fn size(value: &Value) -> usize {
    match value {
        Value::List(items) => 1 + items.iter().map(size).sum::<usize>(),
        Value::Table(fields) => 1 + fields.iter().map(|(_, value)| size(value)).sum::<usize>(),
        _ => 1,
    }
}

fn depth(value: &Value) -> usize {
    match value {
        Value::List(items) => 1 + items.iter().map(depth).max().unwrap_or(0),
        Value::Table(fields) => 1 + fields.iter().map(|(_, value)| depth(value)).max().unwrap_or(0),
        _ => 0,
    }
}

impl Builder<'_> {
    fn offset(&mut self, mark: &Marker) -> usize {
        if self.offsets.is_empty() {
            self.offsets.push(0);
            let bytes = self.text.as_bytes();
            for (index, byte) in bytes.iter().enumerate() {
                if *byte == b'\n' || *byte == b'\r' && bytes.get(index + 1) != Some(&b'\n') {
                    self.offsets.push(index + 1);
                }
            }
        }
        let start = self
            .offsets
            .get(mark.line().saturating_sub(1))
            .copied()
            .unwrap_or(self.text.len());
        let line = &self.text[start..];
        let end = line.find(['\n', '\r']).unwrap_or(line.len());
        start + line[..end].char_indices().nth(mark.col()).map_or(end, |(at, _)| at)
    }

    fn event(&mut self, event: Event, mark: &Marker) -> Result<(), Problem> {
        match event {
            Event::Scalar(text, style, anchor, tag) => {
                let value = scalar(&text, style, tag.as_ref());
                self.node(value, anchor, mark, Some(text))
            }
            Event::SequenceStart(anchor, _) => self.start(Holder::List(Vec::new()), anchor, mark),
            Event::MappingStart(anchor, _) => {
                let holder = Holder::Table {
                    fields: Fields::default(),
                    key: None,
                    merged: Vec::new(),
                };
                self.start(holder, anchor, mark)
            }
            Event::SequenceEnd | Event::MappingEnd => {
                let Some((holder, anchor)) = self.open.pop() else {
                    return Ok(());
                };
                let value = match holder {
                    Holder::List(items) => Value::List(items),
                    Holder::Table { fields, merged, .. } => merge(fields, merged),
                };
                self.node(value, anchor, mark, None)
            }
            Event::Alias(anchor) => {
                let Some(value) = self.anchors.get(&anchor).cloned() else {
                    let at = self.offset(mark);
                    return fail(at, Fault::Invalid);
                };
                self.nodes += size(&value);
                if self.open.len() + depth(&value) > MAX_DEPTH {
                    let at = self.offset(mark);
                    return fail(at, Fault::Complex);
                }
                self.node(value, 0, mark, None)
            }
            _ => Ok(()),
        }
    }

    fn start(&mut self, holder: Holder, anchor: usize, mark: &Marker) -> Result<(), Problem> {
        if self.open.len() >= MAX_DEPTH {
            let at = self.offset(mark);
            return fail(at, Fault::Complex);
        }
        if let Some((Holder::Table { key: None, .. }, _)) = self.open.last() {
            let at = self.offset(mark);
            return fail(at, Fault::Key);
        }
        self.open.push((holder, anchor));
        Ok(())
    }

    fn node(&mut self, value: Value, anchor: usize, mark: &Marker, raw: Option<String>) -> Result<(), Problem> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return fail(0, Fault::Complex);
        }
        if anchor > 0 {
            self.nodes += size(&value);
            self.anchors.insert(anchor, value.clone());
        }
        match self.open.last_mut() {
            None => self.documents.push(value),
            Some((Holder::List(items), _)) => items.push(value),
            Some((Holder::Table { fields, key, merged }, _)) => match key.take() {
                Some((name, _)) if name == "<<" && matches!(value, Value::Table(_) | Value::List(_)) => {
                    merged.push((fields.list.len(), value));
                }
                Some((name, line)) => {
                    if fields.has(&name) {
                        let at = self.offsets.get(line.saturating_sub(1)).copied();
                        let at = at.unwrap_or_else(|| line_start(self.text, line));
                        return fail(at, Fault::Repeated(name));
                    }
                    fields.push(name, value);
                }
                None => {
                    let name = raw.or(match value {
                        Value::Text(text) | Value::Number(text) | Value::Date(text) => Some(text),
                        Value::Bool(value) => Some(value.to_string()),
                        _ => None,
                    });
                    let Some(name) = name else {
                        let at = self.offset(mark);
                        return fail(at, Fault::Key);
                    };
                    *key = Some((name, mark.line()));
                }
            },
        }
        Ok(())
    }
}

fn line_start(text: &str, line: usize) -> usize {
    text.split_inclusive('\n')
        .take(line.saturating_sub(1))
        .map(str::len)
        .sum()
}

fn merge(fields: Fields, merged: Vec<(usize, Value)>) -> Value {
    if merged.is_empty() {
        return Value::Table(fields.list);
    }
    let mut sources = merged.into_iter().peekable();
    let mut out = Fields::default();
    let own: Vec<_> = fields.list.iter().map(|(key, _)| key.clone()).collect();
    let own: std::collections::HashSet<&String> = own.iter().collect();
    let count = fields.list.len();
    let mut rest = fields.list.into_iter();
    for index in 0..=count {
        while let Some((_, source)) = sources.next_if(|(at, _)| *at == index) {
            let tables = match source {
                Value::List(items) => items,
                other => vec![other],
            };
            for table in tables {
                let Value::Table(list) = table else { continue };
                for (key, value) in list {
                    if !out.has(&key) && !own.contains(&key) {
                        out.push(key, value);
                    }
                }
            }
        }
        if let Some((key, value)) = rest.next() {
            out.push(key, value);
        }
    }
    Value::Table(out.list)
}

pub fn is_date(text: &str) -> bool {
    text.len() >= 10 && text.is_ascii() && text.as_bytes()[4] == b'-' && text.parse::<toml::value::Datetime>().is_ok()
}

fn scalar(text: &str, style: TScalarStyle, tag: Option<&Tag>) -> Value {
    let forced = tag.is_some_and(|tag| tag.handle.starts_with("tag:yaml.org") && tag.suffix == "str");
    if style != TScalarStyle::Plain || forced {
        return Value::Text(text.to_owned());
    }
    resolve(text)
}

fn resolve(text: &str) -> Value {
    match text {
        "" | "~" | "null" | "Null" | "NULL" => Value::Null,
        "true" | "True" | "TRUE" => Value::Bool(true),
        "false" | "False" | "FALSE" => Value::Bool(false),
        ".nan" | ".NaN" | ".NAN" => Value::Special(f64::NAN),
        ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "+.INF" => Value::Special(f64::INFINITY),
        "-.inf" | "-.Inf" | "-.INF" => Value::Special(f64::NEG_INFINITY),
        _ if text.as_bytes()[0].is_ascii_alphabetic() => Value::Text(text.to_owned()),
        _ if is_date(text) => Value::Date(text.to_owned()),
        _ => match decimal(text).or_else(|| radix(text).filter(|_| !text.contains(['b', 'X']))) {
            Some(number) => Value::Number(number),
            None => Value::Text(text.to_owned()),
        },
    }
}

fn is_plain(text: &str) -> bool {
    let Some(first) = text.chars().next() else { return false };
    let indicator = match first {
        '-' | '?' | ':' => text[1..]
            .chars()
            .next()
            .is_none_or(|c| c.is_whitespace() || first != '-'),
        c => "[]{},#&*!|>'\"%@`= ".contains(c),
    };
    let word = text.to_ascii_lowercase();
    let reserved = matches!(word.as_str(), "yes" | "no" | "on" | "off" | "y" | "n" | "<<" | "...");
    let numeric = first.is_ascii_digit() || matches!(first, '+' | '-' | '.');
    let digits = text
        .chars()
        .all(|c| c.is_ascii_hexdigit() || "_:.+-eExXoO,TZ ".contains(c));
    !(indicator
        || reserved
        || numeric && digits
        || text.starts_with("---")
        || text.ends_with([' ', ':'])
        || text.contains(": ")
        || text.contains(" #")
        || text.contains(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{feff}'))
        || resolve(text) != Value::Text(text.to_owned()))
}

fn is_simple(text: &str) -> bool {
    let bytes = text.as_bytes();
    text.len() > 5
        && bytes[0].is_ascii_alphabetic()
        && bytes[text.len() - 1] != b' '
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'_' | b'-' | b'.' | b'/' | b','))
}

fn put_text(out: &mut String, text: &str) {
    if is_simple(text) || is_plain(text) {
        out.push_str(text);
    } else {
        out.push_str(&quoted(text));
    }
}

fn quoted(text: &str) -> String {
    if text.contains(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{feff}')) {
        quote(text)
    } else {
        format!("'{}'", text.replace('\'', "''"))
    }
}

pub fn write(value: &Value) -> String {
    let mut out = String::new();
    match value {
        Value::List(items) if !items.is_empty() => list(&mut out, items, 0, false),
        Value::Table(fields) if !fields.is_empty() => table(&mut out, fields, 0, false),
        other => inline(&mut out, other, 0),
    }
    out
}

fn indent(out: &mut String, level: usize) {
    (0..level).for_each(|_| out.push_str("  "));
}

fn is_block(text: &str) -> bool {
    text.trim_end_matches('\n').contains('\n')
        && !text.starts_with([' ', '\n'])
        && !text.contains(|c: char| {
            c.is_control() && !matches!(c, '\n' | '\t') || matches!(c, '\u{2028}' | '\u{2029}' | '\u{feff}')
        })
        && text.lines().all(|line| !line.starts_with('\t'))
}

fn inline(out: &mut String, value: &Value, level: usize) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Value::Number(text) | Value::Date(text) => out.push_str(text),
        Value::Special(number) if number.is_nan() => out.push_str(".nan"),
        Value::Special(number) => out.push_str(if *number > 0.0 { ".inf" } else { "-.inf" }),
        Value::Text(text) if text.contains('\n') && is_block(text) => {
            let body = text.trim_end_matches('\n');
            out.push_str(match text.len() - body.len() {
                0 => "|-",
                1 => "|",
                _ => "|+",
            });
            for line in body.split('\n').chain(text[body.len()..].split('\n').skip(2)) {
                out.push('\n');
                if !line.is_empty() {
                    indent(out, level.max(1));
                    out.push_str(line);
                }
            }
        }
        Value::Text(text) => put_text(out, text),
        Value::List(_) => out.push_str("[]"),
        Value::Table(_) => out.push_str("{}"),
    }
    out.push('\n');
}

fn nested(out: &mut String, value: &Value, level: usize, compact: bool) {
    match value {
        Value::List(items) if !items.is_empty() => {
            out.push_str(if compact { " " } else { "\n" });
            list(out, items, level, compact);
        }
        Value::Table(fields) if !fields.is_empty() => {
            out.push_str(if compact { " " } else { "\n" });
            table(out, fields, level, compact);
        }
        other => {
            out.push(' ');
            inline(out, other, level);
        }
    }
}

fn list(out: &mut String, items: &[Value], level: usize, mut started: bool) {
    for item in items {
        if !std::mem::take(&mut started) {
            indent(out, level);
        }
        out.push('-');
        nested(out, item, level + 1, true);
    }
}

fn table(out: &mut String, fields: &[(String, Value)], level: usize, mut started: bool) {
    for (key, value) in fields {
        if !std::mem::take(&mut started) {
            indent(out, level);
        }
        put_text(out, key);
        out.push(':');
        nested(out, value, level + 1, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn to_json(text: &str) -> String {
        json::write(&parse(text).unwrap(), "").replace('\n', "")
    }

    #[test]
    fn reads_yaml() {
        let text =
            "# c\nz: 1\na: [yes, 0x10, 1.5, ~, '2', 007, .inf]\nt: |\n  x\n  y\nd: 2020-01-02\ns: !!str 5\n1: b\n";
        assert_eq!(
            to_json(text),
            "{\"z\": 1,\"a\": [\"yes\",16,1.5,null,\"2\",\"007\",\"inf\"],\"t\": \"x\\ny\\n\",\"d\": \"2020-01-02\",\
             \"s\": \"5\",\"1\": \"b\"}"
        );
        let merged = "base: &b {x: 1, y: 2}\nitem:\n  k: 0\n  <<: *b\n  y: 3\nlist: *b\n";
        assert_eq!(
            to_json(merged),
            "{\"base\": {\"x\": 1,\"y\": 2},\"item\": {\"k\": 0,\"x\": 1,\"y\": 3},\"list\": {\"x\": 1,\"y\": 2}}"
        );
        assert_eq!(to_json("a: 1\n---\nb: 2\n"), "[{\"a\": 1},{\"b\": 2}]");
        assert_eq!(to_json(""), "null");
    }

    #[test]
    fn reports_problems() {
        assert_eq!(parse("a: 1\nb: 2\na: 3\n"), fail(10, Fault::Repeated("a".into())));
        assert_eq!(parse("a: 1\nè: [1\nb: }\n").unwrap_err().fault, Fault::Invalid);
        assert_eq!(parse("? [a, b]\n: 1\n").unwrap_err().fault, Fault::Key);
        assert_eq!(parse(&"[".repeat(200)).unwrap_err().fault, Fault::Complex);
        let mut bomb = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
        for n in 1..9 {
            let items = vec![format!("*a{}", n - 1); 10].join(", ");
            bomb.push_str(&format!("a{n}: &a{n} [{items}]\n"));
        }
        assert_eq!(parse(&bomb).unwrap_err().fault, Fault::Complex);
    }

    #[test]
    fn writes_what_it_can_read_again() {
        let texts = [
            "",
            " a",
            "a ",
            "a: b",
            "a #b",
            "#a",
            "- a",
            "-a",
            "-",
            "yes",
            "NO",
            "null",
            "~",
            "1",
            "1.0",
            "0x1",
            "1_000",
            "12:30:45",
            "2020-01-01",
            "x\ny",
            "x\ny\n",
            "x\n\ny\n\n\n",
            "\nx",
            "  x\ny",
            "x\r\ny",
            "tab\tx",
            "'",
            "\"",
            "è",
            "a'b",
            "%x",
            "@x",
            "a:",
            "[x]",
            "{x",
            "...",
            "---",
            "--- a",
            "\u{7}",
            "=",
            "<<",
            "|",
            ">",
            "x\n\ty",
            "?",
            "? a",
            ":",
            ":a",
            "!x",
            "&x",
            "*x",
            "+1",
            ".5",
            ".",
            "\u{2028}",
            "x: y\nz",
            "\n",
            "\n\n",
            "true",
            "1e3",
            "x\n y\n",
        ];
        for text in texts {
            let text = Value::Text(text.into());
            let inner = Value::Table(vec![
                ("k".into(), text.clone()),
                ("l".into(), Value::List(vec![text.clone()])),
            ]);
            let value = Value::List(vec![
                inner.clone(),
                text.clone(),
                Value::List(vec![text.clone(), inner]),
            ]);
            let written = write(&value);
            assert_eq!(parse(&written), Ok(value), "{written}");
            assert_eq!(parse(&write(&text)), Ok(text));
        }
        for key in ["a b", "1", "yes", "", "a: b", "è", "x\ny", "- a"] {
            let value = Value::Table(vec![(key.into(), Value::Table(vec![(key.into(), Value::Null)]))]);
            assert_eq!(parse(&write(&value)), Ok(value), "{key}");
        }
    }

    #[test]
    fn writes_nice_blocks() {
        let value = json::parse("{\"a\": [{\"b\": 1, \"c\": [2, []]}, {}], \"t\": \"x\\ny\\n\"}").unwrap();
        assert_eq!(
            write(&value),
            "a:\n  - b: 1\n    c:\n      - 2\n      - []\n  - {}\nt: |\n  x\n  y\n"
        );
    }
}
