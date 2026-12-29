use crate::text::{advance_column, indentation};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    collections::HashSet,
    hash::{BuildHasher, Hasher, RandomState},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortKey {
    Lexicographic,
    IgnoreCase,
    Locale,
    Integer,
    DecimalComma,
    DecimalDot,
    Length,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineOp {
    Sort { key: SortKey, descending: bool },
    Reverse,
    Shuffle,
    RemoveDuplicates,
    RemoveConsecutiveDuplicates,
    RemoveEmpty,
    RemoveBlank,
    TrimTrailing,
    TrimLeading,
    TrimBoth,
    JoinWithSpace,
    TrimAndJoin,
    TabsToSpaces,
    SpacesToTabsLeading,
    SpacesToTabsAll,
}

impl LineOp {
    pub fn apply(self, lines: Vec<&str>, tab_width: usize) -> Vec<String> {
        match self {
            Self::Sort { key, descending } => sort(lines, key, descending),
            Self::Reverse => owned(lines.into_iter().rev()),
            Self::Shuffle => shuffle(lines),
            Self::RemoveDuplicates => {
                let mut seen = HashSet::new();
                owned(lines.into_iter().filter(|l| seen.insert(*l)))
            }
            Self::RemoveConsecutiveDuplicates => {
                let mut lines = lines;
                lines.dedup();
                owned(lines)
            }
            Self::RemoveEmpty => owned(lines.into_iter().filter(|l| !l.is_empty())),
            Self::RemoveBlank => owned(lines.into_iter().filter(|l| !l.trim().is_empty())),
            Self::TrimTrailing => owned(lines.into_iter().map(str::trim_end)),
            Self::TrimLeading => owned(lines.into_iter().map(str::trim_start)),
            Self::TrimBoth => owned(lines.into_iter().map(str::trim)),
            Self::JoinWithSpace => vec![lines.join(" ")],
            Self::TrimAndJoin => vec![
                lines
                    .into_iter()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join(" "),
            ],
            Self::TabsToSpaces => lines
                .into_iter()
                .map(|l| expand_tabs(l, tab_width))
                .collect(),
            Self::SpacesToTabsLeading => lines
                .into_iter()
                .map(|l| {
                    let indent = indentation(l);
                    let rest = &l[indent.len()..];
                    collapse_spaces(indent, tab_width) + rest
                })
                .collect(),
            Self::SpacesToTabsAll => lines
                .into_iter()
                .map(|l| collapse_spaces(l, tab_width))
                .collect(),
        }
    }
}

fn owned<'a>(lines: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    lines.into_iter().map(str::to_owned).collect()
}

fn sort(mut lines: Vec<&str>, key: SortKey, descending: bool) -> Vec<String> {
    match key {
        SortKey::Lexicographic => lines.sort(),
        SortKey::IgnoreCase => lines.sort_by_cached_key(|l| l.to_lowercase()),
        SortKey::Locale => lines.sort_by_cached_key(|l| (fold_accents(l), l.to_lowercase())),
        SortKey::Integer => lines.sort_by(|a, b| natural_cmp(a, b)),
        SortKey::DecimalComma => sort_decimal(&mut lines, ','),
        SortKey::DecimalDot => sort_decimal(&mut lines, '.'),
        SortKey::Length => lines.sort_by_cached_key(|l| l.chars().count()),
    }
    if descending {
        lines.reverse();
    }
    owned(lines)
}

fn fold_accents(line: &str) -> String {
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
    line.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

fn sort_decimal(lines: &mut [&str], separator: char) {
    let parse = |line: &str| -> f64 {
        line.trim()
            .replace(separator, ".")
            .parse()
            .unwrap_or(f64::NEG_INFINITY)
    };
    lines.sort_by(|a, b| parse(a).total_cmp(&parse(b)));
}

fn natural_cmp(a: &str, b: &str) -> Ordering {
    let signed = |s: &str| -> Option<i128> {
        let s = s.trim_start();
        let digits = s.strip_prefix('-').unwrap_or(s);
        let len = digits.bytes().take_while(u8::is_ascii_digit).count();
        let value: i128 = digits[..len].parse().ok()?;
        Some(if s.starts_with('-') { -value } else { value })
    };
    match (signed(a), signed(b)) {
        (Some(x), Some(y)) if x != y => return x.cmp(&y),
        (Some(_), None) => return Ordering::Greater,
        (None, Some(_)) => return Ordering::Less,
        _ => {}
    }
    let (mut left, mut right) = (a, b);
    loop {
        let (Some(x), Some(y)) = (left.chars().next(), right.chars().next()) else {
            return left.len().cmp(&right.len());
        };
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let (nx, rest_x) = take_number(left);
            let (ny, rest_y) = take_number(right);
            let order = nx.len().cmp(&ny.len()).then_with(|| nx.cmp(ny));
            if order != Ordering::Equal {
                return order;
            }
            (left, right) = (rest_x, rest_y);
        } else if x == y {
            left = &left[x.len_utf8()..];
            right = &right[y.len_utf8()..];
        } else {
            return x.cmp(&y);
        }
    }
}

fn take_number(text: &str) -> (&str, &str) {
    let len = text.bytes().take_while(u8::is_ascii_digit).count();
    (text[..len].trim_start_matches('0'), &text[len..])
}

pub fn random_u64() -> u64 {
    RandomState::new().build_hasher().finish()
}

fn shuffle(mut lines: Vec<&str>) -> Vec<String> {
    let mut state = random_u64() | 1;
    for i in (1..lines.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        lines.swap(i, (state % (i as u64 + 1)) as usize);
    }
    owned(lines)
}

fn expand_tabs(line: &str, width: usize) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    for c in line.chars() {
        let next = advance_column(column, c, width);
        if c == '\t' {
            out.extend(std::iter::repeat_n(' ', next - column));
        } else {
            out.push(c);
        }
        column = next;
    }
    out
}

fn collapse_spaces(line: &str, width: usize) -> String {
    let width = width.max(1);
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    let mut pending = 0;
    for c in line.chars() {
        let next = advance_column(column, c, width);
        match c {
            ' ' => {
                pending += 1;
                if next.is_multiple_of(width) {
                    out.push(if pending > 1 || width == 1 { '\t' } else { ' ' });
                    pending = 0;
                }
            }
            '\t' => {
                pending = 0;
                out.push('\t');
            }
            _ => {
                out.extend(std::iter::repeat_n(' ', pending));
                pending = 0;
                out.push(c);
            }
        }
        column = next;
    }
    out.extend(std::iter::repeat_n(' ', pending));
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseOp {
    Upper,
    Lower,
    Proper,
    ProperBlend,
    Sentence,
    SentenceBlend,
    Invert,
    Random,
}

impl CaseOp {
    pub fn apply(self, text: &str) -> String {
        match self {
            Self::Upper => text.to_uppercase(),
            Self::Lower => text.to_lowercase(),
            Self::Proper => capitalize(text, true, |previous, c| {
                !previous.is_alphanumeric() && previous != '\'' && c.is_alphabetic()
            }),
            Self::ProperBlend => capitalize(text, false, |previous, c| {
                !previous.is_alphanumeric() && previous != '\'' && c.is_alphabetic()
            }),
            Self::Sentence => sentence(text, true),
            Self::SentenceBlend => sentence(text, false),
            Self::Invert => text
                .chars()
                .flat_map(|c| flip(c, c.is_lowercase()))
                .collect(),
            Self::Random => {
                let mut bits = random_u64() | 1;
                text.chars()
                    .flat_map(|c| {
                        bits ^= bits << 13;
                        bits ^= bits >> 7;
                        bits ^= bits << 17;
                        flip(c, bits & 1 == 0)
                    })
                    .collect()
            }
        }
    }
}

fn flip(c: char, upper: bool) -> impl Iterator<Item = char> {
    let (up, low) = if upper {
        (Some(c.to_uppercase()), None)
    } else {
        (None, Some(c.to_lowercase()))
    };
    up.into_iter().flatten().chain(low.into_iter().flatten())
}

fn capitalize(text: &str, lower_rest: bool, starts: impl Fn(char, char) -> bool) -> String {
    let mut previous = ' ';
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if starts(previous, c) {
            out.extend(c.to_uppercase());
        } else if lower_rest {
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
        previous = c;
    }
    out
}

fn sentence(text: &str, lower_rest: bool) -> String {
    let mut fresh = true;
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_alphanumeric() {
            if fresh {
                out.extend(c.to_uppercase());
            } else if lower_rest {
                out.extend(c.to_lowercase());
            } else {
                out.push(c);
            }
            fresh = false;
        } else {
            let ends =
                matches!(c, '.' | '!' | '?') && chars.peek().is_none_or(|n| n.is_whitespace());
            let paragraph = c == '\n' && matches!(chars.peek(), Some('\n' | '\r'));
            fresh |= ends || paragraph;
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(op: LineOp, text: &str) -> String {
        op.apply(text.split('\n').collect(), 4).join("\n")
    }

    #[test]
    fn sorting() {
        let sort = |key, descending| LineOp::Sort { key, descending };
        assert_eq!(
            run(sort(SortKey::Lexicographic, false), "b\nB\na"),
            "B\na\nb"
        );
        assert_eq!(run(sort(SortKey::IgnoreCase, true), "b\nC\na"), "C\nb\na");
        assert_eq!(
            run(sort(SortKey::Locale, false), "zeta\nélan\neta"),
            "élan\neta\nzeta"
        );
        assert_eq!(
            run(sort(SortKey::Integer, false), "10\n9\n-3\nx"),
            "x\n-3\n9\n10"
        );
        assert_eq!(
            run(sort(SortKey::Integer, false), "f10\nf9\nf09a"),
            "f9\nf09a\nf10"
        );
        assert_eq!(
            run(sort(SortKey::DecimalComma, false), "1,5\n1,25"),
            "1,25\n1,5"
        );
    }

    #[test]
    fn cleanup() {
        assert_eq!(run(LineOp::RemoveDuplicates, "a\nb\na"), "a\nb");
        assert_eq!(
            run(LineOp::RemoveConsecutiveDuplicates, "a\na\nb\na"),
            "a\nb\na"
        );
        assert_eq!(run(LineOp::RemoveBlank, "a\n  \n\nb"), "a\nb");
        assert_eq!(run(LineOp::TrimAndJoin, " a \n\n b"), "a b");
    }

    #[test]
    fn tabs() {
        assert_eq!(run(LineOp::TabsToSpaces, "a\tb"), "a   b");
        assert_eq!(run(LineOp::SpacesToTabsAll, "a   b    c"), "a\tb\t c");
        assert_eq!(
            run(LineOp::SpacesToTabsLeading, "      a    b"),
            "\t  a    b"
        );
    }

    #[test]
    fn cases() {
        assert_eq!(
            CaseOp::Proper.apply("hELLO wORLD don't"),
            "Hello World Don't"
        );
        assert_eq!(CaseOp::ProperBlend.apply("hELLO"), "HELLO");
        assert_eq!(
            CaseOp::Sentence.apply("ONE two. three 1.5 x"),
            "One two. Three 1.5 x"
        );
        assert_eq!(CaseOp::Invert.apply("aBc"), "AbC");
    }
}
