use std::ops::Range;

use regex::{Regex, RegexBuilder};

use super::context::{CharClass, Context, lossy};
use super::{done, text_reply, value};
use crate::protocol::{Reply, Request};
use crate::sci;

const CHUNK: usize = 1 << 16;
const PATTERN_LIMIT: usize = 1 << 20;

#[derive(Default)]
pub struct SearchState {
    flags: i64,
    compiled: Option<Compiled>,
    captures: Vec<String>,
    snapshot: Option<(i64, String)>,
}

struct Compiled {
    pattern: String,
    flags: i64,
    regex: Regex,
}

struct InvalidPattern;

impl SearchState {
    pub fn release(&mut self) {
        self.snapshot = None;
    }

    fn regex(&mut self, pattern: &str, flags: i64) -> Result<Regex, InvalidPattern> {
        if let Some(compiled) = &self.compiled
            && compiled.flags == flags
            && compiled.pattern == pattern
        {
            return Ok(compiled.regex.clone());
        }
        let source = if flags & sci::FIND_REGEXP == 0 {
            regex::escape(pattern)
        } else {
            pattern.to_owned()
        };
        let regex = RegexBuilder::new(&source)
            .case_insensitive(flags & sci::FIND_MATCH_CASE == 0)
            .dot_matches_new_line(flags & sci::FIND_DOT_MATCHES_NEW_LINE != 0)
            .multi_line(true)
            .crlf(true)
            .size_limit(PATTERN_LIMIT * 10)
            .build()
            .map_err(|_| InvalidPattern)?;
        self.compiled = Some(Compiled {
            pattern: pattern.to_owned(),
            flags,
            regex: regex.clone(),
        });
        Ok(regex)
    }
}

pub fn handle(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    let (w, l) = (request.wparam, request.lparam);
    let length = cx.length();
    match request.message {
        sci::SET_TARGET_START => {
            cx.state.target.0 = cx.position(w);
            done()
        }
        sci::SET_TARGET_END => {
            cx.state.target.1 = cx.position(w);
            done()
        }
        sci::SET_TARGET_RANGE => {
            cx.state.target = (cx.position(w), cx.position(l));
            done()
        }
        sci::GET_TARGET_START => value(cx.state.target.0),
        sci::GET_TARGET_END => value(cx.state.target.1),
        sci::SET_TARGET_START_VIRTUAL_SPACE
        | sci::GET_TARGET_START_VIRTUAL_SPACE
        | sci::SET_TARGET_END_VIRTUAL_SPACE
        | sci::GET_TARGET_END_VIRTUAL_SPACE => done(),
        sci::TARGET_FROM_SELECTION => {
            let (anchor, caret) = cx.main_selection();
            cx.state.target = (anchor.min(caret), anchor.max(caret));
            done()
        }
        sci::TARGET_WHOLE_DOCUMENT => {
            cx.state.target = (0, length);
            done()
        }
        sci::GET_TARGET_TEXT | sci::TARGET_AS_UTF8 => {
            let target = target(cx);
            text_reply(request, cx.text(target))
        }
        sci::REPLACE_TARGET | sci::REPLACE_TARGET_MINIMAL => {
            let text = lossy(&request.text);
            value(replace_target(cx, &text))
        }
        sci::REPLACE_TARGET_RE => {
            let text = expand(&lossy(&request.text), &cx.state.search.captures);
            value(replace_target(cx, &text))
        }
        sci::SET_SEARCH_FLAGS => {
            cx.state.search.flags = w;
            done()
        }
        sci::GET_SEARCH_FLAGS => value(cx.state.search.flags),
        sci::SEARCH_IN_TARGET => {
            let (start, end) = cx.state.target;
            let (start, end) = (cx.position(start as i64), cx.position(end as i64));
            let flags = cx.state.search.flags;
            match find(cx, &lossy(&request.text), flags, start, end) {
                Some(found) => {
                    cx.state.target = (found.start, found.end);
                    value(found.start)
                }
                None => value(-1),
            }
        }
        sci::FIND_TEXT | sci::FIND_TEXT_FULL => {
            let start = cx.position(request.range.0);
            let end = cx.position_or_end(request.range.1);
            match find(cx, &lossy(&request.text), w, start, end) {
                Some(found) => Some(Reply {
                    value: found.start as i64,
                    range: (found.start as i64, found.end as i64),
                    ..Reply::default()
                }),
                None => value(-1),
            }
        }
        sci::SEARCH_ANCHOR => {
            let (anchor, caret) = cx.main_selection();
            cx.state.search_anchor = anchor.min(caret);
            done()
        }
        sci::SEARCH_NEXT | sci::SEARCH_PREV => {
            let anchor = cx.position(cx.state.search_anchor as i64);
            let end = if request.message == sci::SEARCH_NEXT {
                length
            } else {
                0
            };
            match find(cx, &lossy(&request.text), w, anchor, end) {
                Some(found) => {
                    cx.select(found.start, found.end);
                    value(found.start)
                }
                None => value(-1),
            }
        }
        sci::GET_TAG => {
            let tag = usize::try_from(w)
                .ok()
                .filter(|index| (1..=9).contains(index))
                .and_then(|index| cx.state.search.captures.get(index).cloned());
            text_reply(request, tag.unwrap_or_default())
        }
        _ => None,
    }
}

fn target(cx: &Context<'_>) -> Range<usize> {
    let (start, end) = cx.state.target;
    let start = cx.position(start as i64);
    start..cx.position(end as i64).max(start)
}

fn replace_target(cx: &mut Context<'_>, text: &str) -> usize {
    let range = target(cx);
    let start = range.start;
    if !cx.edit(range, text) {
        return 0;
    }
    cx.state.target = (start, start + text.len());
    text.len()
}

fn find(
    cx: &mut Context<'_>,
    pattern: &str,
    flags: i64,
    start: usize,
    end: usize,
) -> Option<Range<usize>> {
    if pattern.is_empty() || pattern.len() > PATTERN_LIMIT {
        return None;
    }
    let Ok(regex) = cx.state.search.regex(pattern, flags) else {
        cx.state.status = sci::STATUS_WARN_REGEX;
        return None;
    };
    if flags & sci::FIND_REGEXP != 0 {
        find_regex(cx, &regex, flags, start, end)
    } else {
        find_literal(cx, &regex, pattern.len(), flags, start, end)
    }
}

fn find_regex(
    cx: &mut Context<'_>,
    regex: &Regex,
    flags: i64,
    start: usize,
    end: usize,
) -> Option<Range<usize>> {
    let length = cx.length();
    let revision = cx.state.revision;
    let text = match cx.state.search.snapshot.take() {
        Some((known, text)) if known == revision && text.len() == length => text,
        _ => cx.text(0..length),
    };
    let allow_empty = flags & sci::FIND_EMPTY_MATCH_MASK != 0;
    let (low, high) = (start.min(end), start.max(end));
    let haystack = &text[..high];
    let mut position = low;
    let mut found = None;
    while position <= high {
        let Some(captures) = regex.captures_at(haystack, position) else {
            break;
        };
        let Some(whole) = captures.get(0) else { break };
        position = if whole.end() > position && !whole.is_empty() {
            whole.end()
        } else {
            whole.end()
                + haystack[whole.end()..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8)
        };
        if (whole.is_empty() && !allow_empty) || !boundaries_match(cx, whole.range(), flags) {
            continue;
        }
        let groups = captures
            .iter()
            .map(|group| group.map_or(String::new(), |group| group.as_str().to_owned()))
            .collect();
        found = Some((whole.range(), groups));
        if start <= end {
            break;
        }
    }
    cx.state.search.snapshot = Some((revision, text));
    let (range, groups) = found?;
    cx.state.search.captures = groups;
    Some(range)
}

fn find_literal(
    cx: &mut Context<'_>,
    regex: &Regex,
    pattern_length: usize,
    flags: i64,
    start: usize,
    end: usize,
) -> Option<Range<usize>> {
    let forward = start <= end;
    let (low, high) = (start.min(end), start.max(end));
    let overlap = pattern_length.saturating_mul(4);
    let mut edge = start;
    loop {
        let (from, to) = if forward {
            (edge, cx.position((edge + CHUNK).min(high) as i64))
        } else {
            (
                cx.position(edge.saturating_sub(CHUNK).max(low) as i64),
                edge,
            )
        };
        let limit = cx.position(to.saturating_add(overlap).min(high) as i64);
        let text = cx.text(from..limit);
        let mut offset = 0;
        let mut last = None;
        while let Some(hit) = regex.find_at(&text, offset) {
            let range = from + hit.start()..from + hit.end();
            if range.start >= to && !(range.start == to && to == high) {
                break;
            }
            offset = hit.start() + text[hit.start()..].chars().next().map_or(1, char::len_utf8);
            if boundaries_match(cx, range.clone(), flags) {
                last = Some(range);
                if forward {
                    break;
                }
            }
        }
        if last.is_some() {
            cx.state.search.captures.clear();
            return last;
        }
        let finished = if forward { to >= high } else { from <= low };
        if finished {
            return None;
        }
        edge = if forward { to } else { from };
    }
}

fn boundaries_match(cx: &Context<'_>, range: Range<usize>, flags: i64) -> bool {
    let starts = || {
        range.start == 0 || {
            let before = cx.character_before(range.start).map(|c| cx.class(c));
            let first = cx.character(range.start).map(|c| cx.class(c));
            before != Some(CharClass::Word) || before != first
        }
    };
    let ends = || {
        range.end >= cx.length() || {
            let after = cx.character(range.end).map(|c| cx.class(c));
            let last = cx.character_before(range.end).map(|c| cx.class(c));
            after != Some(CharClass::Word) || after != last
        }
    };
    if flags & sci::FIND_WHOLE_WORD != 0 {
        starts() && ends()
    } else {
        flags & sci::FIND_WORD_START == 0 || starts()
    }
}

fn expand(template: &str, captures: &[String]) -> String {
    let group = |digit: char| {
        digit
            .to_digit(10)
            .map(|index| captures.get(index as usize).map_or("", String::as_str))
    };
    let mut output = String::with_capacity(template.len());
    let mut rest = template.chars().peekable();
    while let Some(character) = rest.next() {
        let next = rest.peek().copied();
        let replacement = match (character, next) {
            ('\\' | '$', Some(digit)) if digit.is_ascii_digit() => group(digit),
            ('$', Some('&')) => group('0'),
            ('\\', Some('n')) => Some("\n"),
            ('\\', Some('r')) => Some("\r"),
            ('\\', Some('t')) => Some("\t"),
            ('\\', Some('\\')) => Some("\\"),
            _ => None,
        };
        match replacement {
            Some(text) => {
                output.push_str(text);
                rest.next();
            }
            None => output.push(character),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_group_references() {
        let captures = ["ab".to_owned(), "a".to_owned(), "b".to_owned()];
        assert_eq!(expand(r"\2-$1\n$&\\ $x", &captures), "b-a\nab\\ $x");
        assert_eq!(expand(r"\9|\", &captures), r"|\");
    }
}
