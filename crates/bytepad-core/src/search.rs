use fancy_regex::{Captures, Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    #[default]
    Normal,
    Extended,
    Regex,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Query {
    pub pattern: String,
    pub mode: SearchMode,
    pub match_case: bool,
    pub whole_word: bool,
    pub dot_matches_newline: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum SearchError {
    #[error("the pattern is empty")]
    Empty,
    #[error("{0}")]
    Pattern(#[from] Box<fancy_regex::Error>),
}

pub struct Matcher {
    regex: Regex,
    mode: SearchMode,
}

impl Query {
    pub fn literal(pattern: impl Into<String>, match_case: bool, whole_word: bool) -> Self {
        Self {
            pattern: pattern.into(),
            match_case,
            whole_word,
            ..Self::default()
        }
    }

    pub fn compile(&self) -> Result<Matcher, SearchError> {
        if self.pattern.is_empty() {
            return Err(SearchError::Empty);
        }
        let source = match self.mode {
            SearchMode::Normal => fancy_regex::escape(&self.pattern).into_owned(),
            SearchMode::Extended => fancy_regex::escape(&unescape(&self.pattern)).into_owned(),
            SearchMode::Regex => self.pattern.clone(),
        };
        let source = if self.whole_word {
            format!(r"(?<!\w)(?:{source})(?!\w)")
        } else {
            source
        };
        let regex = RegexBuilder::new(&source)
            .case_insensitive(!self.match_case)
            .multi_line(true)
            .crlf(true)
            .dot_matches_new_line(self.dot_matches_newline)
            .build()
            .map_err(Box::new)?;
        Ok(Matcher {
            regex,
            mode: self.mode,
        })
    }
}

impl Matcher {
    pub fn next(&self, text: &str, from: usize) -> Option<Range<usize>> {
        let found = self.regex.find_from_pos(text, from).ok()??;
        Some(found.start()..found.end())
    }

    pub fn iter<'a>(
        &'a self,
        text: &'a str,
        range: Range<usize>,
    ) -> impl Iterator<Item = Range<usize>> + 'a {
        let mut position = range.start;
        std::iter::from_fn(move || {
            if position > range.end {
                return None;
            }
            let found = self.next(text, position).filter(|m| m.end <= range.end)?;
            position = if found.is_empty() {
                found.end + text[found.end..].chars().next().map_or(1, char::len_utf8)
            } else {
                found.end
            };
            Some(found)
        })
    }

    pub fn previous(&self, text: &str, before: usize) -> Option<Range<usize>> {
        const WINDOW: usize = 16 * 1024;
        let mut end = before.min(text.len());
        loop {
            let mut start = end.saturating_sub(WINDOW);
            while !text.is_char_boundary(start) {
                start -= 1;
            }
            let start = text[..start].rfind('\n').map_or(0, |i| i + 1);
            if let Some(found) = self
                .iter(text, start..before)
                .take_while(|m| m.start < end || end == before)
                .last()
            {
                return Some(found);
            }
            if start == 0 {
                return None;
            }
            end = start;
        }
    }

    pub fn replacement(&self, text: &str, found: &Range<usize>, template: &str) -> String {
        match self.mode {
            SearchMode::Normal => template.to_owned(),
            SearchMode::Extended => unescape(template),
            SearchMode::Regex => match self.regex.captures_from_pos(text, found.start) {
                Ok(Some(captures)) => expand(&captures, template),
                _ => template.to_owned(),
            },
        }
    }

    pub fn replace_all(
        &self,
        text: &str,
        range: Range<usize>,
        template: &str,
    ) -> Vec<(Range<usize>, String)> {
        let fixed =
            (self.mode != SearchMode::Regex).then(|| self.replacement("", &(0..0), template));
        self.iter(text, range)
            .map(|found| {
                let new = match &fixed {
                    Some(fixed) => fixed.clone(),
                    None => self.replacement(text, &found, template),
                };
                (found, new)
            })
            .collect()
    }
}

pub fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let rest = chars.as_str();
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('0') => out.push('\0'),
            Some('\\') => out.push('\\'),
            Some(kind @ ('x' | 'u' | 'o' | 'd' | 'b')) => {
                let (radix, len) = match kind {
                    'x' => (16, 2),
                    'u' => (16, 4),
                    'o' => (8, 3),
                    'd' => (10, 3),
                    _ => (2, 8),
                };
                let digits = rest.get(1..1 + len);
                let value = digits
                    .filter(|d| d.chars().all(|c| c.is_digit(radix)))
                    .and_then(|d| u32::from_str_radix(d, radix).ok())
                    .and_then(char::from_u32);
                match value {
                    Some(value) => {
                        out.push(value);
                        chars = rest[1 + len..].chars();
                    }
                    None => {
                        out.push('\\');
                        out.push(kind);
                    }
                }
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum CaseState {
    Keep,
    Upper,
    Lower,
}

struct CaseWriter {
    out: String,
    run: CaseState,
    once: CaseState,
}

impl CaseWriter {
    fn push(&mut self, text: &str) {
        for c in text.chars() {
            let state = match std::mem::replace(&mut self.once, CaseState::Keep) {
                CaseState::Keep => self.run,
                once => once,
            };
            match state {
                CaseState::Keep => self.out.push(c),
                CaseState::Upper => self.out.extend(c.to_uppercase()),
                CaseState::Lower => self.out.extend(c.to_lowercase()),
            }
        }
    }
}

fn expand(captures: &Captures<'_, str>, template: &str) -> String {
    let mut writer = CaseWriter {
        out: String::with_capacity(template.len()),
        run: CaseState::Keep,
        once: CaseState::Keep,
    };
    let mut rest = template;
    while let Some(at) = rest.find(['\\', '$']) {
        writer.push(&rest[..at]);
        let marker = rest.as_bytes()[at];
        rest = &rest[at + 1..];
        let Some(next) = rest.chars().next() else {
            writer.push(if marker == b'$' { "$" } else { "\\" });
            return writer.out;
        };
        let after = &rest[next.len_utf8()..];
        if next.is_ascii_digit() {
            writer.push(captures.group(next as usize - '0' as usize));
            rest = after;
        } else if next == '{'
            && let Some(close) = after.find('}')
        {
            writer.push(captures.named(&after[..close]));
            rest = &after[close + 1..];
        } else if marker == b'$' {
            if next == '&' {
                writer.push(captures.group(0));
                rest = after;
            } else {
                writer.push("$");
            }
        } else {
            match next {
                'U' => writer.run = CaseState::Upper,
                'L' => writer.run = CaseState::Lower,
                'E' => writer.run = CaseState::Keep,
                'u' => writer.once = CaseState::Upper,
                'l' => writer.once = CaseState::Lower,
                'n' | 'r' | 't' => writer.push(&unescape(&format!("\\{next}"))),
                'x' if after.len() >= 2 && after.is_char_boundary(2) => {
                    writer.push(&unescape(&format!("\\x{}", &after[..2])));
                    rest = &after[2..];
                    continue;
                }
                other => writer.push(other.encode_utf8(&mut [0; 4])),
            }
            rest = after;
        }
    }
    writer.push(rest);
    writer.out
}

trait GroupText {
    fn group(&self, index: usize) -> &str;
    fn named(&self, name: &str) -> &str;
}

impl GroupText for Captures<'_, str> {
    fn group(&self, index: usize) -> &str {
        self.get(index).map_or("", |m| m.as_str())
    }

    fn named(&self, name: &str) -> &str {
        match name.parse() {
            Ok(index) => self.group(index),
            Err(_) => self.name(name).map_or("", |m| m.as_str()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regex(pattern: &str) -> Matcher {
        Query {
            pattern: pattern.into(),
            mode: SearchMode::Regex,
            match_case: true,
            ..Query::default()
        }
        .compile()
        .unwrap()
    }

    fn replace(matcher: &Matcher, text: &str, template: &str) -> String {
        let mut out = String::new();
        let mut last = 0;
        for (range, new) in matcher.replace_all(text, 0..text.len(), template) {
            out.push_str(&text[last..range.start]);
            out.push_str(&new);
            last = range.end;
        }
        out + &text[last..]
    }

    #[test]
    fn literal_options() {
        let text = "Foo foobar FOO";
        let count = |case, word| {
            let m = Query::literal("foo", case, word).compile().unwrap();
            m.iter(text, 0..text.len()).count()
        };
        assert_eq!(
            (count(false, false), count(true, false), count(false, true)),
            (3, 1, 2)
        );
    }

    #[test]
    fn whole_word_supports_symbols() {
        let m = Query::literal("$x", true, true).compile().unwrap();
        assert_eq!(m.next("a $x b", 0), Some(2..4));
    }

    #[test]
    fn previous_match() {
        let m = Query::literal("ab", true, false).compile().unwrap();
        assert_eq!(m.previous("ab ab ab", 8), Some(6..8));
        assert_eq!(m.previous("ab ab ab", 6), Some(3..5));
        assert_eq!(m.previous("ab ab ab", 0), None);
        let far = format!("ab\n{}", "x\n".repeat(40_000));
        assert_eq!(m.previous(&far, far.len()), Some(0..2));
    }

    #[test]
    fn line_anchors_respect_crlf() {
        assert_eq!(replace(&regex("$"), "a\r\nb", ";"), "a;\r\nb;");
        assert_eq!(replace(&regex("^"), "a\nb", "> "), "> a\n> b");
    }

    #[test]
    fn replacement_templates() {
        let m = regex(r"(\w+) (?<last>\w+)");
        assert_eq!(replace(&m, "john doe", r"\U$2\E, \u\1"), "DOE, John");
        assert_eq!(replace(&m, "john doe", r"${last}\t$&$"), "doe\tjohn doe$");
        assert_eq!(replace(&regex(r"(a)\1"), "aa a", "b"), "b a");
    }

    #[test]
    fn extended_escapes() {
        assert_eq!(unescape(r"a\tb\x41\u20AC\q\"), "a\tbA€\\q\\");
        let query = Query {
            pattern: r"\r\n".into(),
            mode: SearchMode::Extended,
            ..Query::default()
        };
        assert_eq!(replace(&query.compile().unwrap(), "a\r\nb", r"\n"), "a\nb");
    }

    #[test]
    fn empty_and_invalid_patterns_fail() {
        assert!(Query::default().compile().is_err());
        let bad = Query {
            pattern: "(".into(),
            mode: SearchMode::Regex,
            ..Query::default()
        };
        assert!(bad.compile().is_err());
    }
}
