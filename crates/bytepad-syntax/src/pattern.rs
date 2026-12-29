use regex::{Captures, Regex, RegexBuilder};

use crate::SyntaxError;

const HEAD: &str = "bp_head_";
const DFA_LIMIT: usize = 512 * 1024;

pub(crate) type Range = (usize, usize);

pub(crate) struct Found {
    pub which: usize,
    pub start: usize,
    pub end: usize,
    pub groups: Vec<Option<Range>>,
}

impl Found {
    pub fn expand(&self, template: &str, text: &str, escaped: bool) -> String {
        let mut output = String::with_capacity(template.len());
        let mut chars = template.chars().peekable();
        while let Some(c) = chars.next() {
            let group = (c == '$')
                .then(|| chars.peek().and_then(|digit| digit.to_digit(10)))
                .flatten();
            let Some(group) = group.filter(|group| *group > 0) else {
                output.push(c);
                continue;
            };
            chars.next();
            let range = self.groups.get(group as usize - 1).copied().flatten();
            let value = range.map_or("", |(start, end)| &text[start..end]);
            if escaped {
                output.push_str(&regex::escape(value));
            } else {
                output.push_str(value);
            }
        }
        output
    }
}

pub(crate) struct PatternSet {
    regex: Regex,
    heads: Box<[usize]>,
}

impl PatternSet {
    pub fn new<'a>(
        patterns: impl IntoIterator<Item = &'a str>,
        case_sensitive: bool,
    ) -> Result<Option<Self>, SyntaxError> {
        let patterns: Vec<&str> = patterns.into_iter().collect();
        if patterns.is_empty() {
            return Ok(None);
        }
        let source = patterns
            .iter()
            .enumerate()
            .map(|(index, pattern)| format!("(?P<{HEAD}{index}>{})", simplify_classes(pattern)))
            .collect::<Vec<_>>()
            .join("|");
        let regex = build(&source, case_sensitive).map_err(|reason| {
            let culprit = patterns
                .iter()
                .find(|pattern| build(&simplify_classes(pattern), case_sensitive).is_err())
                .unwrap_or(&patterns[0]);
            SyntaxError::Pattern {
                pattern: (*culprit).to_owned(),
                reason,
            }
        })?;
        let heads = regex
            .capture_names()
            .enumerate()
            .filter(|(_, name)| name.is_some_and(|name| name.starts_with(HEAD)))
            .map(|(index, _)| index)
            .collect();
        Ok(Some(Self { regex, heads }))
    }

    pub fn is_match(&self, text: &str) -> bool {
        self.regex.is_match(text)
    }

    pub fn start(&self, text: &str, at: usize) -> Option<usize> {
        self.regex.find_at(text, at).map(|found| found.start())
    }

    pub fn find(&self, text: &str, at: usize) -> Option<Found> {
        let captures = self.regex.captures_at(text, at)?;
        let range = |captures: &Captures, group| captures.get(group).map(|m| (m.start(), m.end()));
        let which = self
            .heads
            .iter()
            .position(|head| captures.get(*head).is_some())?;
        let head = self.heads[which];
        let next = self.heads.get(which + 1).copied().unwrap_or(captures.len());
        let (start, end) = range(&captures, head)?;
        Some(Found {
            which,
            start,
            end,
            groups: (head + 1..next)
                .map(|group| range(&captures, group))
                .collect(),
        })
    }
}

pub(crate) fn single(pattern: &str, case_sensitive: bool) -> Result<Regex, SyntaxError> {
    build(&simplify_classes(pattern), case_sensitive).map_err(|reason| SyntaxError::Pattern {
        pattern: pattern.to_owned(),
        reason,
    })
}

fn build(source: &str, case_sensitive: bool) -> Result<Regex, String> {
    RegexBuilder::new(source)
        .case_insensitive(!case_sensitive)
        .dfa_size_limit(DFA_LIMIT)
        .build()
        .map_err(|error| error.to_string())
}

fn simplify_classes(pattern: &str) -> String {
    let mut output = String::with_capacity(pattern.len() * 2);
    let mut chars = pattern.chars().peekable();
    let mut depth = 0usize;
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let Some(escaped) = chars.next() else {
                    output.push('\\');
                    break;
                };
                let set = match escaped.to_ascii_lowercase() {
                    'w' => r"0-9A-Za-z_\x{80}-\x{10FFFF}",
                    'd' => "0-9",
                    's' => r" \t\r\n\x0B\x0C",
                    'b' if escaped == 'b' && depth == 0 && chars.peek() != Some(&'{') => {
                        output.push_str(r"(?-u:\b)");
                        continue;
                    }
                    _ => {
                        output.push('\\');
                        output.push(escaped);
                        continue;
                    }
                };
                match (escaped.is_ascii_uppercase(), depth > 0) {
                    (true, _) => output.push_str(&format!("(?-i:[^{set}])")),
                    (false, false) => output.push_str(&format!("(?-i:[{set}])")),
                    (false, true) => output.push_str(set),
                }
            }
            '[' => {
                depth += 1;
                output.push('[');
                if let Some(caret) = chars.next_if_eq(&'^') {
                    output.push(caret);
                }
                if chars.next_if_eq(&']').is_some() {
                    output.push_str(r"\]");
                }
            }
            ']' if depth > 0 => {
                depth -= 1;
                output.push(']');
            }
            _ => output.push(c),
        }
    }
    output
}
