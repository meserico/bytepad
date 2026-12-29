use crate::shared::{find_start, literal_start};
use regex_lite::{Regex, RegexBuilder};
use std::ops::Range;

#[derive(Default)]
pub struct Spec {
    pub terms: Vec<String>,
    pub all: bool,
    pub missing: bool,
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub before: usize,
    pub after: usize,
}

enum Matcher {
    Plain(String),
    Folded(String),
    Pattern(Vec<u8>, Regex),
}

pub struct Filter {
    matchers: Vec<Matcher>,
    all: bool,
    missing: bool,
    before: usize,
    after: usize,
}

impl Filter {
    pub fn new(spec: &Spec) -> Result<Self, String> {
        let mut matchers = Vec::new();
        for term in spec.terms.iter().filter(|term| !term.is_empty()) {
            matchers.push(if spec.regex || spec.whole_word {
                let source = if spec.regex {
                    term.clone()
                } else {
                    regex_lite::escape(term)
                };
                let edge = |c: Option<char>| match c.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    true => r"\b",
                    false => "",
                };
                let source = match (spec.whole_word, spec.regex) {
                    (true, true) => format!(r"\b(?:{source})\b"),
                    (true, false) => {
                        let (start, end) = (edge(term.chars().next()), edge(term.chars().next_back()));
                        format!("{start}{source}{end}")
                    }
                    _ => source,
                };
                let mut builder = RegexBuilder::new(&source);
                let regex = builder.case_insensitive(!spec.match_case).build();
                let start = if spec.regex { literal_start(term) } else { Vec::new() };
                Matcher::Pattern(start, regex.map_err(|_| term.clone())?)
            } else if spec.match_case {
                Matcher::Plain(term.clone())
            } else {
                Matcher::Folded(term.to_lowercase())
            });
        }
        Ok(Self {
            matchers,
            all: spec.all,
            missing: spec.missing,
            before: spec.before,
            after: spec.after,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.matchers.is_empty()
    }

    pub fn cost(&self) -> usize {
        let cost = |matcher: &Matcher| match matcher {
            Matcher::Pattern(start, _) if start.is_empty() => 2200,
            Matcher::Pattern(..) => 800,
            _ => 60,
        };
        500 + self.matchers.iter().map(cost).sum::<usize>()
    }

    fn matches(&self, line: &str) -> bool {
        let folded = self
            .matchers
            .iter()
            .any(|m| matches!(m, Matcher::Folded(_)))
            .then(|| line.to_lowercase());
        let test = |matcher: &Matcher| match matcher {
            Matcher::Plain(term) => line.contains(term.as_str()),
            Matcher::Folded(term) => folded.as_ref().is_some_and(|line| line.contains(term.as_str())),
            Matcher::Pattern(start, regex) => {
                (start.is_empty() || find_start(line, 0, start).is_some()) && regex.is_match(line)
            }
        };
        let found = if self.all {
            self.matchers.iter().all(test)
        } else {
            self.matchers.iter().any(test)
        };
        found != self.missing
    }

    pub fn select(&self, lines: &[(&str, &str)]) -> Vec<Range<usize>> {
        let mut groups: Vec<Range<usize>> = Vec::new();
        for (index, _) in lines.iter().enumerate().filter(|(_, (line, _))| self.matches(line)) {
            let end = (index + 1).saturating_add(self.after).min(lines.len());
            let start = index.saturating_sub(self.before);
            match groups.last_mut() {
                Some(last) if start <= last.end => last.end = last.end.max(end),
                _ => groups.push(start..end),
            }
        }
        groups
    }
}

pub fn invert(groups: &[Range<usize>], count: usize) -> Vec<Range<usize>> {
    let mut gaps = Vec::new();
    let mut at = 0;
    for group in groups {
        if at < group.start {
            gaps.push(at..group.start);
        }
        at = group.end;
    }
    if at < count {
        gaps.push(at..count);
    }
    gaps
}

pub fn removals(lines: &[(&str, &str)], groups: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut starts = Vec::with_capacity(lines.len() + 1);
    let mut at = 0;
    for (line, ending) in lines {
        starts.push(at);
        at += line.len() + ending.len();
    }
    starts.push(at);
    let mut ranges: Vec<Range<usize>> = groups
        .iter()
        .map(|group| starts[group.start]..starts[group.end])
        .collect();
    if let (Some(range), Some(group), Some((_, ""))) = (ranges.last_mut(), groups.last(), lines.last())
        && group.end == lines.len()
        && group.start > 0
    {
        range.start -= lines[group.start - 1].1.len();
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINES: [(&str, &str); 5] = [
        ("Red apple", "\n"),
        ("green", "\r\n"),
        ("red", "\n"),
        ("è blu", "\n"),
        ("x", ""),
    ];

    fn spec(terms: &[&str]) -> Spec {
        Spec {
            terms: terms.iter().map(|t| (*t).to_owned()).collect(),
            ..Spec::default()
        }
    }

    fn rows(spec: &Spec) -> Vec<usize> {
        Filter::new(spec)
            .unwrap()
            .select(&LINES)
            .into_iter()
            .flatten()
            .collect()
    }

    #[test]
    fn selects_lines() {
        assert_eq!(rows(&spec(&["RED"])), [0, 2]);
        assert_eq!(
            rows(&Spec {
                match_case: true,
                ..spec(&["red"])
            }),
            [2]
        );
        assert_eq!(
            rows(&Spec {
                all: true,
                ..spec(&["red", "apple"])
            }),
            [0]
        );
        assert_eq!(
            rows(&Spec {
                missing: true,
                ..spec(&["red", "È"])
            }),
            [1, 4]
        );
        assert_eq!(
            rows(&Spec {
                regex: true,
                ..spec(&["^r.d$", "^x"])
            }),
            [2, 4]
        );
        assert_eq!(
            rows(&Spec {
                whole_word: true,
                ..spec(&["re", "app"])
            }),
            [0usize; 0]
        );
        assert_eq!(
            rows(&Spec {
                before: 1,
                after: 1,
                ..spec(&["green"])
            }),
            [0, 1, 2]
        );
        assert!(
            Filter::new(&Spec {
                regex: true,
                ..spec(&["("])
            })
            .is_err()
        );
    }

    #[test]
    fn removes_groups_and_the_dangling_ending() {
        let groups = [0..1, 3..5];
        assert_eq!(removals(&LINES, &groups), [0..10, 20..29]);
        assert_eq!(invert(&groups, 5).first(), Some(&(1..3)));
        assert_eq!(invert(&[], 0), []);
        assert_eq!(
            removals(&LINES[..2], std::slice::from_ref(&(0..2))).first(),
            Some(&(0..17))
        );
    }
}
