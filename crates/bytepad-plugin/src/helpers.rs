use crate::{DocumentId, Edit, Editor, Error, Selection, Value, Widget};
use std::ops::Range;

const COMPUTE: usize = 3_000_000_000;
const LIVE: usize = 600_000_000;

pub fn fits(length: usize, cost: usize) -> bool {
    length.saturating_mul(cost) <= COMPUTE
}

pub fn fits_live(length: usize, cost: usize) -> bool {
    length.saturating_mul(cost) <= LIVE
}

#[derive(Default, Clone)]
pub struct Form(pub Vec<(String, Value)>);

impl Form {
    pub fn load(editor: &Editor, key: &str) -> Self {
        let stored = editor.load_data(key).ok().flatten();
        Self(
            stored
                .and_then(|json| serde_json::from_str(&json).ok())
                .unwrap_or_default(),
        )
    }

    pub fn store(&self, editor: &Editor, key: &str) -> Result<(), Error> {
        editor.store_data(key, serde_json::to_string(&self.0).ok())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn get(&self, id: &str) -> Option<&Value> {
        self.0.iter().find(|(name, _)| name == id).map(|(_, value)| value)
    }

    pub fn text(&self, id: &str, default: &str) -> String {
        match self.get(id) {
            Some(Value::Text(text)) => text.clone(),
            _ => default.to_owned(),
        }
    }

    pub fn checked(&self, id: &str, default: bool) -> bool {
        match self.get(id) {
            Some(Value::Checked(on)) => *on,
            _ => default,
        }
    }

    pub fn selected(&self, id: &str, default: usize) -> usize {
        match self.get(id) {
            Some(Value::Selected(index)) => *index,
            _ => default,
        }
    }

    pub fn number(&self, id: &str, default: usize) -> usize {
        self.text(id, "").trim().parse().unwrap_or(default).min(100_000)
    }

    pub fn input(&self, id: &str, label: String, default: &str) -> Widget {
        Widget::Input {
            id: id.into(),
            label,
            value: self.text(id, default),
        }
    }

    pub fn checkbox(&self, id: &str, label: String, default: bool) -> Widget {
        Widget::Checkbox {
            id: id.into(),
            label,
            value: self.checked(id, default),
        }
    }

    pub fn choice(&self, id: &str, label: String, options: Vec<String>, default: usize) -> Widget {
        Widget::Choice {
            id: id.into(),
            label,
            selected: self.selected(id, default).min(options.len().saturating_sub(1)),
            options,
        }
    }
}

pub fn skip(bytes: &[u8], at: usize, plain: impl Fn(u8) -> bool) -> usize {
    let rest = bytes.get(at..).unwrap_or_default();
    rest.iter()
        .position(|b| !plain(*b))
        .map_or(bytes.len(), |offset| at + offset)
}

pub fn is_plain(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte >= 0x80 || matches!(byte, b' ' | b'_' | b'.')
}

pub fn literal_start(pattern: &str) -> Vec<u8> {
    let bytes = pattern.as_bytes();
    if bytes.contains(&b'|') {
        return Vec::new();
    }
    let literal = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'_' | b'-' | b'=' | b'<' | b'"' | b'/');
    let mut length = bytes.iter().take_while(|b| literal(b)).count();
    if matches!(bytes.get(length), Some(b'*' | b'?' | b'{')) {
        length = length.saturating_sub(1);
    }
    bytes[..length].to_ascii_lowercase()
}

pub fn find_start(text: &str, from: usize, start: &[u8]) -> Option<usize> {
    let bytes = text.as_bytes();
    let first = *start.first()?;
    let mut at = from;
    loop {
        at += bytes.get(at..)?.iter().position(|b| b.to_ascii_lowercase() == first)?;
        if bytes.get(at..at + start.len())?.eq_ignore_ascii_case(start) {
            return Some(at);
        }
        at += 1;
    }
}

pub fn split_lines(text: &str) -> Vec<(&str, &str)> {
    let bytes = text.as_bytes();
    let mut lines = Vec::new();
    let (mut start, mut at) = (0, 0);
    while at < bytes.len() {
        if bytes[at] != b'\n' && bytes[at] != b'\r' {
            at += 1;
            continue;
        }
        let length = 1 + usize::from(bytes[at..].starts_with(b"\r\n"));
        lines.push((&text[start..at], &text[at..at + length]));
        at += length;
        start = at;
    }
    if start < bytes.len() {
        lines.push((&text[start..], ""));
    }
    lines
}

pub fn char_width(c: char) -> usize {
    match c as u32 {
        0..=0x1f | 0x7f..=0x9f => 0,
        0x300..=0x36f | 0x200b..=0x200f | 0x20d0..=0x20ff | 0xfe00..=0xfe0f | 0xfe20..=0xfe2f => 0,
        0x1100..=0x115f
        | 0x2e80..=0x303e
        | 0x3041..=0xa4cf
        | 0xac00..=0xd7a3
        | 0xf900..=0xfaff
        | 0xfe30..=0xfe6f
        | 0xff00..=0xff60
        | 0xffe0..=0xffe6
        | 0x1f300..=0x1f64f
        | 0x1f680..=0x1f6ff
        | 0x1f900..=0x1f9ff
        | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

pub fn width_from(text: &str, start: usize, tab: usize) -> usize {
    text.chars().fold(start, |column, c| match c {
        '\t' => column + tab.max(1) - column % tab.max(1),
        ' '..='~' => column + 1,
        _ => column + char_width(c),
    })
}

pub fn string_end(line: &str, at: usize) -> Option<usize> {
    let quote = line.as_bytes()[at];
    let before = line[..at].chars().next_back();
    if quote == b'\'' && before.is_some_and(|c| c == '&' || c == '<' || c.is_alphanumeric()) {
        return None;
    }
    let mut chars = line[at + 1..].char_indices();
    while let Some((offset, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '\n' | '\r' if quote != b'`' => return None,
            _ if c == quote as char => return Some(at + 1 + offset + 1),
            _ => {}
        }
    }
    None
}

pub fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

pub fn line_range(editor: &Editor, document: DocumentId, range: Range<usize>) -> Result<Range<usize>, Error> {
    let first = editor.line_at(document, range.start)?;
    let mut last = editor.line_at(document, range.end)?;
    if last > first && editor.line_start(document, last)? == range.end {
        last -= 1;
    }
    Ok(first..last + 1)
}

pub fn selected_lines(editor: &Editor, document: DocumentId) -> Result<Vec<Range<usize>>, Error> {
    let mut groups: Vec<Range<usize>> = Vec::new();
    for selection in editor.selections(document)? {
        let lines = line_range(editor, document, selection.range())?;
        match groups.last_mut() {
            Some(last) if lines.start <= last.end => last.end = last.end.max(lines.end),
            _ => groups.push(lines),
        }
    }
    Ok(groups)
}

pub fn byte_range(editor: &Editor, document: DocumentId, lines: Range<usize>) -> Result<Range<usize>, Error> {
    Ok(editor.line_start(document, lines.start)?..editor.line_start(document, lines.end)?)
}

pub fn changed_lines(start: usize, before: &str, after: &[String]) -> Vec<Edit> {
    let mut at = start;
    let mut edits = Vec::new();
    for ((line, ending), new) in split_lines(before).into_iter().zip(after) {
        if line != new {
            edits.push(Edit {
                range: at..at + line.len(),
                text: new.clone(),
            });
        }
        at += line.len() + ending.len();
    }
    edits
}

pub fn select(editor: &Editor, document: DocumentId, range: Range<usize>) -> Result<(), Error> {
    let selection = Selection {
        anchor: range.start,
        caret: range.end,
    };
    editor.set_selections(document, vec![selection])
}
