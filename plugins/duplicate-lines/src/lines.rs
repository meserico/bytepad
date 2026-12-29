use std::{
    borrow::Cow,
    collections::HashMap,
    hash::{BuildHasherDefault, Hasher},
    ops::Range,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Options {
    pub ignore_case: bool,
    pub ignore_space: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    pub range: Range<usize>,
    pub end: usize,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Group {
    pub lines: Vec<usize>,
}

pub fn split(text: &str) -> Vec<Line> {
    let bytes = text.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while at < bytes.len() {
        if !matches!(bytes[at], b'\n' | b'\r') {
            at += 1;
            continue;
        }
        let range = start..at;
        at += if bytes[at] == b'\r' && bytes.get(at + 1) == Some(&b'\n') {
            2
        } else {
            1
        };
        lines.push(Line { range, end: at });
        start = at;
    }
    if start < bytes.len() {
        lines.push(Line {
            range: start..bytes.len(),
            end: bytes.len(),
        });
    }
    lines
}

pub fn cut(text: &str, length: usize) -> &str {
    let mut end = text.len().min(length);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn key(line: &str, options: Options) -> Cow<'_, str> {
    let mut key = Cow::Borrowed(line);
    if options.ignore_space {
        key = Cow::Owned(line.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    if options.ignore_case {
        key = Cow::Owned(key.to_lowercase());
    }
    key
}

#[derive(Default)]
struct Mixer(u64);

impl Hasher for Mixer {
    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            self.0 = (self.0.rotate_left(23) ^ u64::from_le_bytes(word)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
    }

    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 32
    }
}

pub fn group(text: &str, lines: &[Line], options: Options) -> Vec<Group> {
    let mut places: HashMap<Cow<str>, usize, BuildHasherDefault<Mixer>> = HashMap::default();
    let mut groups: Vec<Group> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let next = groups.len();
        let place = *places.entry(key(&text[line.range.clone()], options)).or_insert(next);
        if place == next {
            groups.push(Group::default());
        }
        groups[place].lines.push(index);
    }
    groups
}

pub fn repeated(text: &str, lines: &[Line], options: Options) -> Vec<Group> {
    let mut groups = group(text, lines, options);
    groups.retain(|group| group.lines.len() > 1 && !text[lines[group.lines[0]].range.clone()].trim().is_empty());
    groups.sort_by_key(|group| std::cmp::Reverse(group.lines.len()));
    groups
}

pub fn keep(text: &str, options: Options, wants_repeated: bool) -> String {
    let lines = split(text);
    let mut kept = vec![false; lines.len()];
    for group in group(text, &lines, options) {
        let wanted = (group.lines.len() > 1) == wants_repeated;
        group.lines.iter().for_each(|line| kept[*line] = wanted);
    }
    let chosen = lines.iter().zip(&kept).filter(|(_, kept)| **kept);
    let mut out: String = chosen.map(|(line, _)| &text[line.range.start..line.end]).collect();
    if !text.ends_with(['\n', '\r']) {
        let length = out
            .strip_suffix("\r\n")
            .or_else(|| out.strip_suffix(['\n', '\r']))
            .map(str::len);
        out.truncate(length.unwrap_or(out.len()));
    }
    out
}

pub fn count(text: &str, options: Options) -> String {
    let lines = split(text);
    let mut groups = group(text, &lines, options);
    groups.retain(|group| !text[lines[group.lines[0]].range.clone()].trim().is_empty());
    groups.sort_by_key(|group| std::cmp::Reverse(group.lines.len()));
    let row = |group: &Group| {
        format!(
            "{}\t{}\n",
            group.lines.len(),
            &text[lines[group.lines[0]].range.clone()]
        )
    };
    groups.iter().map(row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "b\r\na\r\nB \r\n\r\nb\r\n\r\nè";

    #[test]
    fn keeps_repeated_or_unique() {
        let exact = Options::default();
        let loose = Options {
            ignore_case: true,
            ignore_space: true,
        };
        assert_eq!(keep(TEXT, exact, true), "b\r\n\r\nb\r\n");
        assert_eq!(keep(TEXT, exact, false), "a\r\nB \r\nè");
        assert_eq!(keep(TEXT, loose, false), "a\r\nè");
        assert_eq!(keep("a\nb\nb", exact, false), "a");
        assert_eq!(keep("", exact, true), "");
    }

    #[test]
    fn counts_by_frequency() {
        assert_eq!(count(TEXT, Options::default()), "2\tb\n1\ta\n1\tB \n1\tè\n");
        let lines = split(TEXT);
        let found = repeated(TEXT, &lines, Options::default());
        assert_eq!(found, [Group { lines: vec![0, 4] }]);
    }
}
