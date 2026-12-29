use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Object,
    Array,
    Scalar,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Label {
    Root,
    Key(Range<usize>),
    Index(usize),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Node {
    pub depth: usize,
    pub parent: Option<usize>,
    pub label: Label,
    pub kind: Kind,
    pub range: Range<usize>,
    pub count: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    Unexpected,
    Unfinished,
    Value,
    String,
    Key,
    Colon,
    Comma,
    Large,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Problem {
    pub at: usize,
    pub fault: Fault,
}

#[derive(Default)]
pub struct Parsed {
    pub nodes: Vec<Node>,
    pub problem: Option<Problem>,
}

pub fn parse(text: &str, relaxed: bool) -> Parsed {
    let mut parser = Parser {
        text,
        bytes: text.as_bytes(),
        at: 0,
        relaxed,
        nodes: Vec::with_capacity(text.len() / 16 + 8),
    };
    let problem = parser.run().err();
    Parsed {
        nodes: parser.nodes,
        problem,
    }
}

const MAX_NODES: usize = 200_000;
const ENDS: [u8; 256] = {
    let mut ends = [0; 256];
    let marks = b" \t\n\r,:[]{}\"'/";
    let mut index = 0;
    while index < marks.len() {
        ends[marks[index] as usize] = 1;
        index += 1;
    }
    ends
};

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    relaxed: bool,
    nodes: Vec<Node>,
}

type Step<T> = Result<T, Problem>;

fn fail<T>(at: usize, fault: Fault) -> Step<T> {
    Err(Problem { at, fault })
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn blank(&mut self) -> Step<bool> {
        let mut breaks = false;
        while let Some(byte) = self.bytes.get(self.at) {
            if matches!(byte, b' ' | b'\t') {
                self.at += 1;
            } else if matches!(byte, b'\n' | b'\r') {
                breaks = true;
                self.at += 1;
            } else if !matches!(byte, b'/' | 0xef) || !self.comment()? {
                break;
            }
        }
        Ok(breaks)
    }

    #[inline(never)]
    fn comment(&mut self) -> Step<bool> {
        let rest = &self.text[self.at..];
        if rest.starts_with("//") {
            self.at += rest.find(['\n', '\r']).unwrap_or(rest.len());
        } else if let Some(body) = rest.strip_prefix("/*") {
            match body.find("*/") {
                Some(length) => self.at += length + 4,
                None => return fail(self.at, Fault::Unfinished),
            }
        } else if rest.starts_with('\u{feff}') {
            self.at += 3;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    fn string(&mut self) -> Step<Range<usize>> {
        let start = self.at;
        let quote = self.bytes[start];
        self.at += 1;
        while let Some(byte) = self.bytes.get(self.at) {
            if *byte == quote {
                self.at += 1;
                return Ok(start..self.at);
            }
            if *byte == b'\\' {
                self.escape()?;
            } else if *byte < b' ' && !(self.relaxed && *byte == b'\t') {
                return fail(self.at, Fault::String);
            } else {
                self.at += 1;
            }
        }
        fail(start, Fault::String)
    }

    #[inline(never)]
    fn escape(&mut self) -> Step<()> {
        self.at += match self.bytes.get(self.at + 1) {
            Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => 2,
            Some(b'u') if self.has_code(self.at + 2) => 6,
            Some(b'\r') if self.relaxed && self.bytes.get(self.at + 2) == Some(&b'\n') => 3,
            Some(c) if self.relaxed && c.is_ascii() => 2,
            _ => return fail(self.at, Fault::String),
        };
        Ok(())
    }

    fn has_code(&self, at: usize) -> bool {
        let digits = self.bytes.get(at..at + 4);
        digits.is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
    }

    fn word(&mut self) -> Range<usize> {
        let start = self.at;
        while let Some(byte) = self.bytes.get(self.at)
            && ENDS[usize::from(*byte)] == 0
        {
            self.at += 1;
        }
        start..self.at
    }

    fn scalar(&mut self) -> Step<Range<usize>> {
        if self.peek() == Some(b'"') {
            return self.string();
        }
        self.plain()
    }

    #[inline(never)]
    fn plain(&mut self) -> Step<Range<usize>> {
        match self.peek() {
            None => return fail(self.at, Fault::Unfinished),
            Some(b'\'') if self.relaxed => return self.string(),
            Some(b'-' | b'+' | b'.' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z') => {}
            Some(_) => return fail(self.at, Fault::Unexpected),
        }
        let range = self.word();
        let word = &self.text[range.clone()];
        let digits = !word.starts_with('0') && word.bytes().all(|b| b.is_ascii_digit());
        let valid = digits || matches!(word, "true" | "false" | "null" | "0") || is_number(word);
        if valid || self.relaxed && is_relaxed_number(word) {
            Ok(range)
        } else {
            fail(range.start, Fault::Value)
        }
    }

    fn key(&mut self) -> Step<Range<usize>> {
        let range = if self.peek() == Some(b'"') {
            self.string()?
        } else {
            self.bare_key()?
        };
        self.blank()?;
        if self.peek() != Some(b':') {
            let ended = self.peek().is_none();
            return fail(self.at, if ended { Fault::Unfinished } else { Fault::Colon });
        }
        self.at += 1;
        self.blank()?;
        Ok(range)
    }

    #[inline(never)]
    fn bare_key(&mut self) -> Step<Range<usize>> {
        if self.peek().is_none() {
            return fail(self.at, Fault::Unfinished);
        }
        if !self.relaxed {
            return fail(self.at, Fault::Key);
        }
        if self.peek() == Some(b'\'') {
            return self.string();
        }
        let range = self.word();
        if range.is_empty() {
            return fail(self.at, Fault::Key);
        }
        Ok(range)
    }

    fn value(&mut self, parent: Option<usize>, depth: usize) -> Step<Kind> {
        let label = match parent {
            None => Label::Root,
            Some(p) if self.nodes[p].kind == Kind::Object => Label::Key(self.key()?),
            Some(p) => Label::Index(self.nodes[p].count),
        };
        let start = self.at;
        let kind = match self.peek() {
            Some(b'{') => Kind::Object,
            Some(b'[') => Kind::Array,
            _ => Kind::Scalar,
        };
        let range = if kind == Kind::Scalar {
            self.scalar()?
        } else {
            self.at += 1;
            start..self.text.len()
        };
        if self.nodes.len() >= MAX_NODES {
            return fail(start, Fault::Large);
        }
        if let Some(parent) = parent {
            self.nodes[parent].count += 1;
        }
        self.nodes.push(Node {
            depth,
            parent,
            label,
            kind,
            range,
            count: 0,
        });
        Ok(kind)
    }

    fn run(&mut self) -> Step<()> {
        let mut open: Vec<usize> = Vec::with_capacity(32);
        self.blank()?;
        if self.peek().is_none() {
            return fail(self.at, Fault::Unfinished);
        }
        loop {
            let parent = open.last().copied();
            let closes = parent.is_some_and(|p| {
                let closing = if self.nodes[p].kind == Kind::Object { b'}' } else { b']' };
                self.peek() == Some(closing)
            });
            if closes {
                self.at += 1;
                if let Some(node) = open.pop() {
                    self.nodes[node].range.end = self.at;
                }
            } else if self.value(parent, open.len())? != Kind::Scalar {
                open.push(self.nodes.len() - 1);
                self.blank()?;
                continue;
            }
            let breaks = self.blank()?;
            if open.is_empty() || self.peek() != Some(b',') {
                if self.ends(open.is_empty(), breaks)? {
                    return Ok(());
                }
            } else {
                self.at += 1;
                self.blank()?;
            }
        }
    }

    fn ends(&self, outside: bool, breaks: bool) -> Step<bool> {
        match self.peek() {
            None if outside => Ok(true),
            None => fail(self.at, Fault::Unfinished),
            Some(_) if outside && breaks => Ok(false),
            Some(b'}' | b']') if !outside => Ok(false),
            Some(_) if outside => fail(self.at, Fault::Unexpected),
            Some(b'"' | b'{' | b'[' | b'-' | b'\'' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z') => {
                fail(self.at, Fault::Comma)
            }
            Some(_) => fail(self.at, Fault::Unexpected),
        }
    }
}

fn is_number(word: &str) -> bool {
    let word = word.strip_prefix('-').unwrap_or(word);
    let digits = |text: &str| text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let whole = digits(word);
    if whole == 0 || whole > 1 && word.starts_with('0') {
        return false;
    }
    let mut rest = &word[whole..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let count = digits(fraction);
        if count == 0 {
            return false;
        }
        rest = &fraction[count..];
    }
    if let Some(exponent) = rest.strip_prefix(['e', 'E']) {
        let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        return !exponent.is_empty() && digits(exponent) == exponent.len();
    }
    rest.is_empty()
}

fn is_relaxed_number(word: &str) -> bool {
    let word = word.strip_prefix(['+', '-']).unwrap_or(word);
    if let Some(hex) = word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) {
        return !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    let numeric = word.starts_with(|c: char| c.is_ascii_digit() || c == '.');
    matches!(word, "Infinity" | "NaN") || numeric && word.parse::<f64>().is_ok()
}

pub fn unquote(raw: &str) -> String {
    let Some(quote) = raw.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
        return raw.to_owned();
    };
    let body = &raw[1..];
    let body = body.strip_suffix(quote).unwrap_or(body);
    let mut out = String::with_capacity(body.len());
    let mut units: Vec<u16> = Vec::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        let next = if c == '\\' { chars.next() } else { None };
        if next == Some('u') {
            let code: String = chars.by_ref().take(4).collect();
            units.push(u16::from_str_radix(&code, 16).unwrap_or(0xfffd));
            continue;
        }
        flush(&mut out, &mut units);
        match next {
            None => out.push(c),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('\n' | '\r') => {}
            Some(other) => out.push(other),
        }
    }
    flush(&mut out, &mut units);
    out
}

fn flush(out: &mut String, units: &mut Vec<u16>) {
    out.push_str(&String::from_utf16_lossy(units));
    units.clear();
}

pub fn path(text: &str, nodes: &[Node], index: usize) -> String {
    let mut parts = Vec::new();
    let mut next = Some(index);
    while let Some(node) = next.and_then(|index| nodes.get(index)) {
        parts.push(match &node.label {
            Label::Root => "$".to_owned(),
            Label::Index(index) => format!("[{index}]"),
            Label::Key(range) => {
                let raw = &text[range.clone()];
                let key = unquote(raw);
                let plain = key.starts_with(|c: char| c.is_alphabetic() || c == '_')
                    && key.chars().all(|c| c.is_alphanumeric() || c == '_');
                match (plain, raw.starts_with('"')) {
                    (true, _) => format!(".{key}"),
                    (_, true) => format!("[{raw}]"),
                    _ => format!("[\"{}\"]", key.replace('\\', "\\\\").replace('"', "\\\"")),
                }
            }
        });
        next = node.parent;
    }
    parts.reverse();
    parts.concat()
}

pub fn node_at(nodes: &[Node], offset: usize) -> Option<usize> {
    let start = |node: &Node| match &node.label {
        Label::Key(range) => range.start,
        _ => node.range.start,
    };
    let mut found = nodes.partition_point(|node| start(node) <= offset).checked_sub(1)?;
    while offset > nodes[found].range.end || offset == nodes[found].range.end && nodes[found].kind != Kind::Scalar {
        found = nodes[found].parent?;
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fault(text: &str) -> Option<(usize, Fault)> {
        parse(text, false).problem.map(|p| (p.at, p.fault))
    }

    #[test]
    fn builds_nodes_with_places() {
        let text = "{\"a\": [1, {\"b\": \"è\"},], // c\n \"x y\": null /* d */ }";
        let parsed = parse(text, false);
        assert_eq!(parsed.problem, None);
        let shown: Vec<_> = parsed
            .nodes
            .iter()
            .map(|n| (n.depth, &text[n.range.clone()], n.count))
            .collect();
        assert_eq!(shown[0], (0, text, 2));
        assert_eq!(shown[1], (1, "[1, {\"b\": \"è\"},]", 2));
        assert_eq!(shown[4], (3, "\"è\"", 0));
        assert_eq!(shown[5], (1, "null", 0));
        assert_eq!(path(text, &parsed.nodes, 4), "$.a[1].b");
        assert_eq!(path(text, &parsed.nodes, 5), "$[\"x y\"]");
        let at = |needle: &str| node_at(&parsed.nodes, text.find(needle).unwrap());
        assert_eq!(
            (at("è"), at("\"b"), at("1,"), at("// c")),
            (Some(4), Some(4), Some(2), Some(0))
        );
        assert_eq!(node_at(&parsed.nodes, text.len()), None);
        assert_eq!(node_at(&[], 0), None);
    }

    #[test]
    fn explains_errors() {
        assert_eq!(fault(""), Some((0, Fault::Unfinished)));
        assert_eq!(fault("{\"a\" 1}"), Some((5, Fault::Colon)));
        assert_eq!(fault("[1 2]"), Some((3, Fault::Comma)));
        assert_eq!(fault("[01]"), Some((1, Fault::Value)));
        assert_eq!(fault("{a: 1}"), Some((1, Fault::Key)));
        assert_eq!(fault("[\"a\nb\"]"), Some((3, Fault::String)));
        assert_eq!(fault("[1}"), Some((2, Fault::Unexpected)));
        assert_eq!(fault("[1"), Some((2, Fault::Unfinished)));
        assert_eq!(fault("{} x"), Some((3, Fault::Unexpected)));
        assert_eq!(fault("[,]"), Some((1, Fault::Unexpected)));
        assert_eq!(fault("[/*"), Some((1, Fault::Unfinished)));
    }

    #[test]
    fn reads_lines_and_relaxed_syntax() {
        let lines = parse("{\"a\":1}\n{\"a\":2}\n", false);
        assert_eq!((lines.problem, lines.nodes.len()), (None, 4));
        let relaxed = parse("{a: 'it\\'s', 'b': +.5, c: 0xFF, d: Infinity,}", true);
        assert_eq!((relaxed.problem, relaxed.nodes.len()), (None, 5));
    }

    #[test]
    fn numbers_and_strings() {
        assert!(["0", "-1.5e+3", "10", "0.1"].iter().all(|n| is_number(n)));
        assert!(!["", "-", "1.", ".5", "1e", "01", "+1"].iter().any(|n| is_number(n)));
        assert_eq!(unquote("\"a\\n\\u00e8\\ud83d\\ude00\\\"\""), "a\nè😀\"");
    }

    #[test]
    fn never_panics() {
        let text = "[{\"è\": [\"\\u00e8\", 'é', -1.5, tru]}, /* è */ null]";
        for end in (0..=text.len()).filter(|end| text.is_char_boundary(*end)) {
            for relaxed in [false, true] {
                parse(&text[..end], relaxed);
                parse(&text[end..], relaxed);
            }
        }
        parse(&"[".repeat(100_000), false);
    }
}
