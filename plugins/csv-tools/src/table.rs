use std::{borrow::Cow, collections::HashMap, ops::Range};

pub const DELIMITERS: [u8; 4] = *b",;\t|";
pub const MAX_CELLS: usize = 1_000_000;
const SAMPLE: usize = 16 * 1024;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Record {
    pub range: Range<usize>,
    pub line: usize,
    fields: Range<usize>,
    pub bad_quotes: bool,
}

pub type Parts = (Vec<Record>, Vec<Range<usize>>);

pub struct Table<'a> {
    pub text: &'a str,
    pub delimiter: u8,
    pub records: Vec<Record>,
    fields: Vec<Range<usize>>,
}

pub fn detect(text: &str, prefer_tab: bool) -> u8 {
    let mut end = text.len().min(SAMPLE);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let complete = end == text.len();
    let mut best = (0.0, 0, if prefer_tab { b'\t' } else { b',' });
    for delimiter in DELIMITERS {
        let mut table = Table::parse(&text[..end], delimiter);
        if !complete && table.records.len() > 1 {
            table.records.pop();
        }
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for record in table.records.iter().filter(|r| !r.range.is_empty()) {
            *counts.entry(record.fields.len()).or_default() += 1;
        }
        let total: usize = counts.values().sum();
        let common = counts
            .into_iter()
            .filter(|(width, _)| *width > 1)
            .max_by_key(|(w, n)| (*n, *w));
        let Some((width, rows)) = common else { continue };
        let bonus = if prefer_tab && delimiter == b'\t' { 1.0 } else { 0.0 };
        let share = rows as f64 / total as f64 + bonus;
        if share > best.0 + 1e-9 || (share - best.0).abs() < 1e-9 && width > best.1 {
            best = (share, width, delimiter);
        }
    }
    best.2
}

struct Parser<'a> {
    bytes: &'a [u8],
    delimiter: u8,
    ends: [bool; 256],
    at: usize,
    line: usize,
    fields: Vec<Range<usize>>,
}

impl Parser<'_> {
    fn record(&mut self) -> Record {
        let (start, first, line) = (self.at, self.fields.len(), self.line);
        let mut bad_quotes = false;
        loop {
            let field = self.at;
            if matches!(self.bytes.get(field), Some(b' ' | b'"')) {
                bad_quotes |= !self.quoted();
            }
            let quoted = self.at > field;
            let rest = self.at;
            while let Some(byte) = self.bytes.get(self.at) {
                if self.ends[usize::from(*byte)] {
                    if *byte != b'"' {
                        break;
                    }
                    bad_quotes = true;
                }
                self.at += 1;
            }
            bad_quotes |= quoted && self.at > rest;
            self.fields.push(field..self.at);
            if self.bytes.get(self.at) != Some(&self.delimiter) {
                break;
            }
            self.at += 1;
        }
        let end = self.at;
        if let Some(byte) = self.bytes.get(end) {
            let pair = *byte == b'\r' && self.bytes.get(end + 1) == Some(&b'\n');
            self.at += if pair { 2 } else { 1 };
            self.line += 1;
        }
        Record {
            range: start..end,
            line,
            fields: first..self.fields.len(),
            bad_quotes,
        }
    }

    #[inline(never)]
    fn quoted(&mut self) -> bool {
        let mut open = self.at;
        while self.bytes.get(open) == Some(&b' ') {
            open += 1;
        }
        if self.bytes.get(open) != Some(&b'"') {
            return true;
        }
        let Some(end) = closing(self.bytes, open + 1) else {
            return false;
        };
        self.line += breaks(&self.bytes[open..end]);
        self.at = end + 1;
        while self.bytes.get(self.at) == Some(&b' ') {
            self.at += 1;
        }
        true
    }
}

impl<'a> Table<'a> {
    pub fn parse(text: &'a str, delimiter: u8) -> Self {
        let mut ends = [false; 256];
        for byte in [delimiter, b'\n', b'\r', b'"'] {
            ends[usize::from(byte)] = true;
        }
        let mut parser = Parser {
            bytes: text.as_bytes(),
            delimiter,
            ends,
            at: 0,
            line: 0,
            fields: Vec::with_capacity(text.len() / 10 + 8),
        };
        let mut records = Vec::with_capacity(text.len() / 40 + 8);
        while parser.at < parser.bytes.len() && parser.fields.len() <= MAX_CELLS {
            records.push(parser.record());
        }
        Self {
            text,
            delimiter,
            records,
            fields: parser.fields,
        }
    }

    pub fn cells(&self) -> usize {
        self.fields.len()
    }

    pub fn from_parts(text: &'a str, delimiter: u8, parts: Parts) -> Self {
        Self {
            text,
            delimiter,
            records: parts.0,
            fields: parts.1,
        }
    }

    pub fn into_parts(self) -> Parts {
        (self.records, self.fields)
    }

    pub fn fields(&self, record: &Record) -> &[Range<usize>] {
        &self.fields[record.fields.clone()]
    }

    pub fn raw(&self, record: &Record, column: usize) -> &'a str {
        self.fields(record)
            .get(column)
            .map_or("", |range| &self.text[range.clone()])
    }

    pub fn value(&self, record: &Record, column: usize) -> Cow<'a, str> {
        value(self.raw(record, column))
    }

    pub fn is_blank(&self, record: &Record) -> bool {
        record.range.is_empty()
    }

    pub fn width(&self) -> usize {
        self.records.iter().map(|record| record.fields.len()).max().unwrap_or(0)
    }

    pub fn usual_width(&self) -> usize {
        let mut counts: Vec<usize> = vec![0; self.width() + 1];
        let mut best = 0;
        for record in self.records.iter().filter(|r| !self.is_blank(r)) {
            counts[record.fields.len()] += 1;
        }
        for (width, count) in counts.iter().enumerate() {
            if *count > counts[best] {
                best = width;
            }
        }
        let first = self
            .records
            .iter()
            .find(|r| !self.is_blank(r))
            .map_or(0, |r| r.fields.len());
        if counts[first] == counts[best] { first } else { best }
    }

    pub fn rewrite(&self, mut write: impl FnMut(&mut String, &Record)) -> String {
        let mut out = String::with_capacity(self.text.len());
        let mut at = 0;
        for record in &self.records {
            out.push_str(&self.text[at..record.range.start]);
            write(&mut out, record);
            at = record.range.end;
        }
        out.push_str(&self.text[at..]);
        out
    }
}

pub fn cut(text: &str, length: usize) -> &str {
    let mut end = text.len().min(length);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn closing(bytes: &[u8], mut at: usize) -> Option<usize> {
    loop {
        at += bytes[at..].iter().position(|b| *b == b'"')?;
        if bytes.get(at + 1) != Some(&b'"') {
            return Some(at);
        }
        at += 2;
    }
}

fn breaks(bytes: &[u8]) -> usize {
    let ends = |(index, byte): (usize, &u8)| *byte == b'\n' || *byte == b'\r' && bytes.get(index + 1) != Some(&b'\n');
    bytes.iter().enumerate().filter(|found| ends(*found)).count()
}

pub fn is_quoted(raw: &str) -> bool {
    match raw.as_bytes().first() {
        Some(b'"') => true,
        Some(b' ') => raw.trim_start_matches(' ').starts_with('"'),
        _ => false,
    }
}

pub fn value(raw: &str) -> Cow<'_, str> {
    if !is_quoted(raw) {
        return Cow::Borrowed(raw);
    }
    let trimmed = raw.trim_matches(' ');
    match trimmed.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) {
        Some(body) if body.contains('"') => Cow::Owned(body.replace("\"\"", "\"")),
        Some(body) => Cow::Borrowed(body),
        None => Cow::Borrowed(raw),
    }
}

pub fn quote(value: &str, delimiter: u8) -> Cow<'_, str> {
    if value.contains([char::from(delimiter), '"', '\n', '\r']) {
        Cow::Owned(format!("\"{}\"", value.replace('"', "\"\"")))
    } else {
        Cow::Borrowed(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(text: &str, delimiter: u8) -> Vec<Vec<String>> {
        let table = Table::parse(text, delimiter);
        let row = |r: &Record| {
            (0..table.fields(r).len())
                .map(|c| table.value(r, c).into_owned())
                .collect()
        };
        table.records.iter().map(row).collect()
    }

    #[test]
    fn reads_quotes_breaks_and_endings() {
        let text = "a,\"b,\"\"c\"\"\",\r\n\"x\ny\", \"z\" ,è\r\n";
        assert_eq!(cells(text, b','), [["a", "b,\"c\"", ""], ["x\ny", "z", "è"]]);
        let table = Table::parse(text, b',');
        assert_eq!(table.records[1].line, 1);
        assert_eq!(Table::parse("\"a\nb\"\nc", b',').records[1].line, 2);
        assert_eq!(cells("", b','), Vec::<Vec<String>>::new());
        assert_eq!(cells("\n", b','), [[""]]);
    }

    #[test]
    fn notices_wrong_quotes() {
        let bad = |text: &str| {
            Table::parse(text, b',')
                .records
                .iter()
                .map(|r| r.bad_quotes)
                .collect::<Vec<_>>()
        };
        assert_eq!(bad("\"a\"b,c\na\"b,c\n\"a\",b\n"), [true, true, false]);
        assert_eq!(bad("a,\"b\nc,d"), [true, false]);
        assert_eq!(bad("\""), [true]);
    }

    #[test]
    fn finds_the_delimiter() {
        assert_eq!(detect("a;b;c\n1,5;2;3\n1,6;2;3\n", false), b';');
        assert_eq!(detect("a\tb\n1, 2, 3\t4\n", false), b'\t');
        assert_eq!(detect("a|b\nc|d\n", false), b'|');
        assert_eq!(detect("\"a;b;c\",x\n\"d\",y", false), b',');
        assert_eq!(detect("one\ntwo", false), b',');
        assert_eq!(detect("one\ntwo", true), b'\t');
        assert_eq!(detect("", false), b',');
    }
}
