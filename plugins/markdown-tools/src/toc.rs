use crate::scan::{Change, Line, heading, lines, underline};
use std::collections::{HashMap, HashSet};

struct Heading {
    level: usize,
    label: String,
    anchor: String,
}

fn close(text: &[char], from: usize, open: char, end: char) -> Option<usize> {
    let mut depth = 0;
    for (index, c) in text.iter().enumerate().skip(from) {
        depth += i32::from(*c == open) - i32::from(*c == end);
        if depth == 0 {
            return Some(index);
        }
    }
    None
}

fn without_links(title: &str) -> String {
    let text: Vec<char> = title.chars().collect();
    let mut result = String::new();
    let mut at = 0;
    while at < text.len() {
        let image = text[at] == '!' && text.get(at + 1) == Some(&'[');
        let start = at + usize::from(image);
        let escaped = at > 0 && text[at - 1] == '\\';
        if text[start] == '['
            && !escaped
            && let Some(end) = close(&text, start, '[', ']')
            && let Some(last) = match text.get(end + 1) {
                Some('(') => close(&text, end + 1, '(', ')'),
                Some('[') => close(&text, end + 1, '[', ']'),
                _ => None,
            }
        {
            if !image {
                let inner: String = text[start + 1..end].iter().collect();
                result.push_str(&without_images(&inner));
            }
            at = last + 1;
        } else {
            result.push(text[at]);
            at += 1;
        }
    }
    result.trim().to_owned()
}

fn without_images(text: &str) -> String {
    match text.find("![").and_then(|at| Some((at, text[at..].find(')')?))) {
        Some((at, end)) => format!("{}{}", &text[..at], &text[at + end + 1..]),
        None => text.to_owned(),
    }
}

fn anchor(label: &str) -> String {
    let mut plain = String::new();
    let mut code = false;
    let text: Vec<char> = label.chars().collect();
    let word = |at: Option<usize>| at.and_then(|at| text.get(at)).is_some_and(|c| c.is_alphanumeric());
    let mut at = 0;
    while let Some(c) = text.get(at).copied() {
        at += 1;
        match c {
            '`' => code = !code,
            '<' if !code
                && text.get(at).is_some_and(|c| c.is_ascii_alphabetic() || *c == '/')
                && text[at..].contains(&'>') =>
            {
                at += text[at..].iter().position(|c| *c == '>').map_or(0, |end| end + 1);
            }
            '_' if !code && !(word((at - 1).checked_sub(1)) && word(Some(at))) && label.matches('_').count() > 1 => {}
            ' ' => plain.push('-'),
            '-' | '_' => plain.push(c),
            c if c.is_alphanumeric() || matches!(c, '\u{300}'..='\u{36f}' | '\u{900}'..='\u{dff}' | '\u{200d}') => {
                plain.extend(c.to_lowercase());
            }
            _ => {}
        }
    }
    plain
}

fn headings(lines: &[Line], skip: Option<(usize, usize)>) -> Vec<Heading> {
    let mut found = Vec::new();
    let mut used = HashSet::new();
    let mut copies: HashMap<String, usize> = HashMap::new();
    for (index, line) in lines.iter().enumerate() {
        if line.code || skip.is_some_and(|(first, last)| (first..=last).contains(&index)) {
            continue;
        }
        let Some((level, title)) = heading(line.text).or_else(|| Some((underline(lines, index)?, line.text.trim())))
        else {
            continue;
        };
        let label = without_links(title);
        let base = anchor(&label);
        let mut anchor = base.clone();
        let copy = copies.entry(base.clone()).or_default();
        while !used.insert(anchor.clone()) {
            *copy += 1;
            anchor = format!("{base}-{copy}");
        }
        if !label.is_empty() {
            found.push(Heading { level, label, anchor });
        }
    }
    found
}

fn render(headings: &[Heading], (from, to): (usize, usize), eol: &str) -> String {
    let shown = headings.iter().filter(|heading| (from..=to).contains(&heading.level));
    let mut parents: Vec<usize> = Vec::new();
    let mut text = format!("<!-- toc {from}-{to} -->{eol}{eol}");
    for heading in shown {
        while parents.last().is_some_and(|level| *level >= heading.level) {
            parents.pop();
        }
        let indent = "  ".repeat(parents.len());
        parents.push(heading.level);
        text.push_str(&format!("{indent}- [{}](#{}){eol}", heading.label, heading.anchor));
    }
    text.push_str(&format!("{eol}<!-- /toc -->"));
    text
}

fn inside<'a>(line: &'a Line) -> Option<&'a str> {
    let comment = line.text.trim().strip_prefix("<!--")?.strip_suffix("-->")?;
    (!line.code).then(|| comment.trim())
}

pub fn suggest(text: &str) -> (usize, usize) {
    let levels: Vec<usize> = headings(&lines(text), None)
        .iter()
        .map(|heading| heading.level)
        .collect();
    let lowest = levels.iter().min().copied().unwrap_or(1);
    let title = levels.len() > 1 && levels.iter().filter(|level| **level == lowest).count() == 1;
    let from = (lowest + usize::from(title)).min(6);
    (from, (from + 2).min(6))
}

pub fn update(text: &str, eol: &str) -> Option<Change> {
    let lines = lines(text);
    let first = lines
        .iter()
        .position(|line| inside(line).is_some_and(|comment| comment == "toc" || comment.starts_with("toc ")))?;
    let last = (first..lines.len())
        .find(|index| inside(&lines[*index]) == Some("/toc"))
        .unwrap_or(first);
    let options = inside(&lines[first])
        .unwrap_or_default()
        .trim_start_matches("toc")
        .trim();
    let levels = options
        .split_once('-')
        .and_then(|(from, to)| Some((from.trim().parse().ok()?, to.trim().parse().ok()?)))
        .unwrap_or_else(|| suggest(text));
    let made = render(&headings(&lines, Some((first, last))), levels, eol);
    Some((lines[first].start..lines[last].range().end, made))
}

pub fn create(text: &str, levels: (usize, usize), eol: &str) -> String {
    render(&headings(&lines(text), None), levels, eol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors() {
        let list = |text| {
            headings(&lines(text), None)
                .into_iter()
                .map(|h| h.anchor)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            list("# Hello, World!\n# Hello World\n# Hello World\n"),
            ["hello-world", "hello-world-1", "hello-world-2"]
        );
        assert_eq!(
            list("# Perché così? È\n# 日本語 テスト"),
            ["perché-così-è", "日本語-テスト"]
        );
        assert_eq!(
            list("# `a_b` _c_ x_y *z*\n# [L](http://x) ![i](y) b"),
            ["a_b-c-x_y-z", "l--b"]
        );
        assert_eq!(list("Setext\n---\n```\n# no\n```\n#\n# <b>x</b>"), ["setext", "x"]);
    }

    #[test]
    fn inserts_and_updates() {
        let text = "# T\n## A\n### B [x](y)\n## A\n";
        assert_eq!(suggest(text), (2, 4));
        let made = create(text, (2, 4), "\n");
        assert_eq!(
            made,
            "<!-- toc 2-4 -->\n\n- [A](#a)\n  - [B x](#b-x)\n- [A](#a-1)\n\n<!-- /toc -->"
        );
        let page = format!("{made}\n{text}## C\n");
        let (range, new) = update(&page, "\n").unwrap();
        assert_eq!(range, 0..made.len());
        assert!(new.contains("- [C](#c)\n\n<!-- /toc -->"));
        assert!(
            update(&format!("<!-- toc -->\n{text}"), "\n")
                .unwrap()
                .1
                .starts_with("<!-- toc 2-4 -->")
        );
        assert_eq!(update(text, "\n"), None);
    }
}
