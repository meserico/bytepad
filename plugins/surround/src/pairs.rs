use crate::shared::{is_plain, skip, string_end};
use std::ops::Range;

#[derive(Clone, PartialEq, Debug)]
pub struct Pair {
    pub open: Range<usize>,
    pub close: Range<usize>,
}

impl Pair {
    pub fn inner(&self) -> Range<usize> {
        self.open.end..self.close.start
    }

    pub fn outer(&self) -> Range<usize> {
        self.open.start..self.close.end
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Wanted {
    Surrounding,
    Larger,
    Brackets,
}

fn closing(c: char) -> Option<char> {
    Some(match c {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '<' => '>',
        '«' => '»',
        '“' => '”',
        '‘' => '’',
        _ => return None,
    })
}

struct Search<'a> {
    text: &'a str,
    selection: Range<usize>,
    wanted: Wanted,
    best: Option<Pair>,
    touching: Option<Pair>,
}

impl Search<'_> {
    fn offer(&mut self, pair: Pair) {
        let selection = &self.selection;
        let (inner, outer) = (pair.inner(), pair.outer());
        let innermost = |best: &Option<Pair>| best.as_ref().is_none_or(|best| best.open.start < pair.open.start);
        if inner.start <= selection.start && selection.end <= inner.end {
            let done = self.wanted == Wanted::Larger && !selection.is_empty() && inner == *selection;
            if !done && innermost(&self.best) {
                self.best = Some(pair);
            }
        } else {
            let touches = selection.is_empty() && (outer.start == selection.start || outer.end == selection.start);
            let exact = !selection.is_empty() && outer == *selection && self.wanted != Wanted::Larger;
            if touches || exact {
                self.touching = Some(pair);
            }
        }
    }

    fn scan(&mut self, range: Range<usize>) {
        let text = &self.text[..range.end];
        let bytes = text.as_bytes();
        let mut open: Vec<(char, usize)> = Vec::new();
        let mut at = range.start;
        while let Some(c) = text[at..].chars().next() {
            if c.is_ascii() && is_plain(c as u8) {
                at = skip(bytes, at, |b| b < 0x80 && is_plain(b));
                continue;
            }
            let next = at + c.len_utf8();
            if matches!(c, '"' | '\'' | '`')
                && let Some(end) = string_end(text, at)
            {
                if self.wanted != Wanted::Brackets {
                    self.offer(Pair {
                        open: at..at + 1,
                        close: end - 1..end,
                    });
                    if at < self.selection.start && self.selection.end < end {
                        self.scan(at + 1..end - 1);
                    }
                }
                at = end;
                continue;
            }
            if self.wanted == Wanted::Brackets && !matches!(c, '(' | '[' | '{' | ')' | ']' | '}') {
                at = next;
                continue;
            }
            let blank = |b: Option<&u8>| b.is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'-' | b'<'));
            if c == '<' && blank(bytes.get(next)) || c == '>' && (at == 0 || blank(bytes.get(at - 1))) {
                at = next;
                continue;
            }
            if closing(c).is_some() {
                open.push((c, at));
            } else if matches!(c, ')' | ']' | '}' | '>' | '»' | '”' | '’') {
                let weak = matches!(c, '>' | '»' | '”' | '’');
                let found = match weak {
                    true => open
                        .last()
                        .filter(|(c2, _)| closing(*c2) == Some(c))
                        .map(|_| open.len() - 1),
                    false => open.iter().rposition(|(c2, _)| closing(*c2) == Some(c)),
                };
                if let Some(index) = found {
                    let start = open[index].1;
                    open.truncate(index);
                    let length = open_length(text, start);
                    if c != '>' || !text[start..at].contains(['\n', '\r']) {
                        self.offer(Pair {
                            open: start..start + length,
                            close: at..next,
                        });
                    }
                }
            }
            at = next;
        }
    }
}

fn open_length(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(0, char::len_utf8)
}

pub fn find(text: &str, selection: Range<usize>, wanted: Wanted) -> Option<Pair> {
    let mut search = Search {
        text,
        selection,
        wanted,
        best: None,
        touching: None,
    };
    search.scan(0..text.len());
    let Search {
        selection,
        best,
        touching,
        ..
    } = search;
    match touching {
        Some(pair) if best.is_none() || !selection.is_empty() => Some(pair),
        _ => best,
    }
}

pub fn mirror(open: &str) -> String {
    let swap = |c| match c {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '<' => '>',
        '«' => '»',
        '“' => '”',
        '‘' => '’',
        '¿' => '?',
        '¡' => '!',
        c => c,
    };
    open.chars().rev().map(swap).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(text: &str, selection: Range<usize>, wanted: Wanted) -> Option<&str> {
        find(text, selection, wanted).map(|pair| &text[pair.inner()])
    }

    #[test]
    fn innermost_pair_respects_strings() {
        let text = "f(a, [b, ')'], \"x (y) z\")";
        assert_eq!(inside(text, 7..7, Wanted::Surrounding), Some("b, ')'"));
        assert_eq!(inside(text, 3..3, Wanted::Surrounding), Some(&text[2..24]));
        assert_eq!(inside(text, 19..19, Wanted::Surrounding), Some("y"));
        assert_eq!(inside(text, 16..16, Wanted::Surrounding), Some("x (y) z"));
        assert_eq!(inside(text, 16..16, Wanted::Brackets), Some(&text[2..24]));
        assert_eq!(inside("a -> b <c, d> e < f", 9..9, Wanted::Surrounding), Some("c, d"));
        assert_eq!(inside("x < y && z > w", 5..5, Wanted::Surrounding), None);
        assert_eq!(inside("«è “ok”»", 8..8, Wanted::Surrounding), Some("ok"));
        assert_eq!(inside("don't (it's) x", 8..8, Wanted::Surrounding), Some("it's"));
    }

    #[test]
    fn selection_grows() {
        assert_eq!(inside("((a))", 2..3, Wanted::Larger), Some("(a)"));
        assert_eq!(inside("((a))", 2..3, Wanted::Surrounding), Some("a"));
        assert_eq!(inside("(a)", 0..3, Wanted::Surrounding), Some("a"));
        assert_eq!(inside("x (a)", 5..5, Wanted::Surrounding), Some("a"));
        assert_eq!(inside("(a", 1..1, Wanted::Surrounding), None);
        for odd in ["", ")", "'", "‘", "»é", "(]", "<>"] {
            find(odd, 0..0, Wanted::Surrounding);
        }
        assert_eq!(mirror("/*("), ")*/");
    }
}
