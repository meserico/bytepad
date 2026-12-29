use crate::scan::{heading, marker};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Bold,
    Italic,
    Strike,
    Code,
}

struct Found {
    outer: Range<usize>,
    inner: Range<usize>,
    mark: char,
    count: usize,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '\'' | '’')
}

pub fn target(line: &str, range: Range<usize>) -> Range<usize> {
    if range.is_empty() {
        let before = line[..range.start].chars().rev().take_while(|c| is_word(*c));
        let after = line[range.end..].chars().take_while(|c| is_word(*c));
        let before: usize = before.map(char::len_utf8).sum();
        let after: usize = after.map(char::len_utf8).sum();
        return range.start - before..range.end + after;
    }
    let mut start = range.start;
    let quote = line.len() - line.trim_start_matches([' ', '\t', '>']).len();
    let lead = quote + marker(&line[quote..]).unwrap_or(0);
    let lead = lead
        + ["[ ] ", "[x] ", "[X] "]
            .iter()
            .find(|mark| line[lead..].starts_with(**mark))
            .map_or(0, |mark| mark.len());
    let lead = match heading(&line[lead..]) {
        Some((_, title)) => line[lead..].find(title).map_or(lead, |at| lead + at),
        None => lead,
    };
    start = start.max(lead).min(range.end);
    let text = &line[start..range.end];
    start += text.len() - text.trim_start().len();
    start..start + text.trim().len()
}

fn look(line: &str, range: &Range<usize>, mark: char) -> Found {
    let text = &line[range.clone()];
    let run = |chars: &mut dyn Iterator<Item = char>| chars.take_while(|c| *c == mark).count();
    let ends = run(&mut text.chars())
        .min(run(&mut text.chars().rev()))
        .min(text.len() / 2);
    let sides = run(&mut line[..range.start].chars().rev()).min(run(&mut line[range.end..].chars()));
    Found {
        outer: range.start - sides..range.end + sides,
        inner: range.start + ends..range.end - ends,
        mark,
        count: ends + sides,
    }
}

fn find(line: &str, range: &Range<usize>, style: Style) -> (Found, bool) {
    match style {
        Style::Code => {
            let found = look(line, range, '`');
            let on = found.count > 0;
            (found, on)
        }
        Style::Strike => {
            let found = look(line, range, '~');
            let on = found.count >= 2;
            (found, on)
        }
        Style::Bold | Style::Italic => {
            let is_on = |count: usize| {
                if style == Style::Bold {
                    count >= 2
                } else {
                    count % 2 == 1
                }
            };
            let low = look(line, range, '_');
            if low.count > 0 && is_on(low.count) {
                return (low, true);
            }
            let star = look(line, range, '*');
            let on = is_on(star.count);
            (star, on)
        }
    }
}

pub fn is_on(line: &str, range: &Range<usize>, style: Style) -> bool {
    find(line, range, style).1
}

pub fn set(line: &str, range: &Range<usize>, style: Style, on: bool) -> Option<(Range<usize>, String, usize)> {
    let (found, now) = find(line, range, style);
    if now == on {
        return None;
    }
    let inner = &line[found.inner.clone()];
    let step = if style == Style::Italic { 1 } else { 2 };
    let (count, pad) = match style {
        Style::Code if on => {
            let longest = inner.split(|c| c != '`').map(str::len).max().unwrap_or(0);
            (longest + 1, inner.starts_with('`') || inner.ends_with('`'))
        }
        Style::Code => (0, false),
        _ if on => (found.count + step, false),
        _ => (found.count - step, false),
    };
    let fence = found.mark.to_string().repeat(count);
    let pad = if pad { " " } else { "" };
    let text = format!("{fence}{pad}{inner}{pad}{fence}");
    Some((found.outer, text, count + pad.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toggle(line: &str, range: Range<usize>, style: Style) -> String {
        let range = target(line, range);
        let on = !is_on(line, &range, style);
        let (outer, text, _) = set(line, &range, style, on).unwrap();
        format!("{}{text}{}", &line[..outer.start], &line[outer.end..])
    }

    #[test]
    fn styles_toggle() {
        assert_eq!(toggle("a word b", 1..7, Style::Bold), "a **word** b");
        assert_eq!(toggle("a **word** b", 4..8, Style::Bold), "a word b");
        assert_eq!(toggle("a **word** b", 2..10, Style::Italic), "a ***word*** b");
        assert_eq!(toggle("a ***word*** b", 5..9, Style::Bold), "a *word* b");
        assert_eq!(toggle("__x__", 2..3, Style::Bold), "x");
        assert_eq!(toggle("perché", 3..3, Style::Strike), "~~perché~~");
        assert_eq!(toggle("a`b", 0..3, Style::Code), "``a`b``");
        assert_eq!(toggle("`x`", 0..3, Style::Code), "x");
        assert_eq!(toggle("- [ ] a b", 0..9, Style::Bold), "- [ ] **a b**");
        assert_eq!(toggle("## a", 0..4, Style::Italic), "## *a*");
        assert_eq!(toggle("", 0..0, Style::Bold), "****");
    }
}
