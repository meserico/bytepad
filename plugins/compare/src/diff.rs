use bytepad_plugin::{Decorations, LineTone};
use similar::{Algorithm, DiffOp, capture_diff_slices};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Options {
    pub ignore_space: bool,
    pub ignore_case: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Hunk {
    pub left: Range<usize>,
    pub right: Range<usize>,
}

struct Side<'a> {
    lines: Vec<&'a str>,
    starts: Vec<usize>,
    out: Decorations,
}

impl<'a> Side<'a> {
    fn new(text: &'a str) -> Self {
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(at, _)| at + 1));
        Self {
            lines: text.split('\n').map(|line| line.trim_end_matches('\r')).collect(),
            starts,
            out: Decorations {
                aligned: true,
                ..Decorations::default()
            },
        }
    }

    fn pad(&mut self, end: usize, rows: usize) {
        match end.checked_sub(1) {
            _ if rows == 0 => {}
            Some(line) => self.out.gaps.push((line, rows)),
            None => self.out.lead += rows,
        }
    }

    fn mark(&mut self, line: usize, words: &[Range<usize>]) {
        let start = self.starts[line];
        let spans = words
            .iter()
            .map(|w| (start + w.start..start + w.end, LineTone::Changed));
        self.out.spans.extend(spans);
    }
}

fn normalize(line: &str, options: Options) -> String {
    let kept = line.chars().filter(|c| !(options.ignore_space && c.is_whitespace()));
    if options.ignore_case {
        kept.flat_map(char::to_lowercase).collect()
    } else {
        kept.collect()
    }
}

fn words(line: &str) -> Vec<Range<usize>> {
    let class = |c: char| {
        if c.is_alphanumeric() || c == '_' {
            0
        } else if c.is_whitespace() {
            1
        } else {
            2
        }
    };
    let mut out: Vec<(Range<usize>, u8)> = Vec::new();
    for (at, c) in line.char_indices() {
        let (end, kind) = (at + c.len_utf8(), class(c));
        match out.last_mut() {
            Some((range, last)) if *last == kind && kind != 2 => range.end = end,
            _ => out.push((at..end, kind)),
        }
    }
    out.into_iter().map(|(range, _)| range).collect()
}

fn changed_words(left: &str, right: &str) -> [Vec<Range<usize>>; 2] {
    let ranges = [words(left), words(right)];
    let texts = [
        ranges[0].iter().map(|r| &left[r.clone()]).collect::<Vec<_>>(),
        ranges[1].iter().map(|r| &right[r.clone()]).collect::<Vec<_>>(),
    ];
    let mut out = [Vec::new(), Vec::new()];
    for op in capture_diff_slices(Algorithm::Myers, &texts[0], &texts[1]) {
        if matches!(op, DiffOp::Equal { .. }) {
            continue;
        }
        out[0].extend_from_slice(&ranges[0][op.old_range()]);
        out[1].extend_from_slice(&ranges[1][op.new_range()]);
    }
    out
}

pub fn compare(left: &str, right: &str, options: Options) -> (Vec<Hunk>, [Decorations; 2]) {
    let (mut a, mut b) = (Side::new(left), Side::new(right));
    let keys = |side: &Side<'_>| -> Vec<String> { side.lines.iter().map(|line| normalize(line, options)).collect() };
    let mut hunks = Vec::new();
    for op in capture_diff_slices(Algorithm::Patience, &keys(&a), &keys(&b)) {
        if matches!(op, DiffOp::Equal { .. }) {
            continue;
        }
        let hunk = Hunk {
            left: op.old_range(),
            right: op.new_range(),
        };
        let shared = hunk.left.len().min(hunk.right.len());
        for offset in 0..shared {
            let (l, r) = (hunk.left.start + offset, hunk.right.start + offset);
            let [old, new] = changed_words(a.lines[l], b.lines[r]);
            a.mark(l, &old);
            b.mark(r, &new);
            a.out.lines.push((l, LineTone::Changed));
            b.out.lines.push((r, LineTone::Changed));
        }
        a.out
            .lines
            .extend(hunk.left.clone().skip(shared).map(|line| (line, LineTone::Removed)));
        b.out
            .lines
            .extend(hunk.right.clone().skip(shared).map(|line| (line, LineTone::Added)));
        a.pad(hunk.left.end, hunk.right.len() - shared);
        b.pad(hunk.right.end, hunk.left.len() - shared);
        hunks.push(hunk);
    }
    (hunks, [a.out, b.out])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_insertions_and_marks_words() {
        let (hunks, [left, right]) = compare("a\nb one\nc", "new\na\nb two\nc\nd", Options::default());
        assert_eq!(hunks.len(), 3);
        assert_eq!((left.lead, right.lead), (1, 0));
        assert_eq!(left.gaps, [(2, 1)]);
        assert_eq!(left.spans, [(4..7, LineTone::Changed)]);
        assert_eq!(
            right.lines,
            [(0, LineTone::Added), (2, LineTone::Changed), (4, LineTone::Added)]
        );
    }

    #[test]
    fn options_hide_small_differences() {
        let options = Options {
            ignore_space: true,
            ignore_case: true,
        };
        assert!(compare("A  b\r\n", "a b\n", options).0.is_empty());
        assert_eq!(compare("A b", "a b", Options::default()).0.len(), 1);
    }
}
