use crate::shared::{indent_of, is_plain, skip, string_end, width_from};
use std::ops::Range;

#[derive(Clone, PartialEq, Debug)]
pub enum Symbol {
    Equals,
    Colon,
    Comma,
    FatArrow,
    ThinArrow,
    SlashComment,
    HashComment,
    Bar,
    Spaces,
    Text(String),
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Padding {
    #[default]
    Automatic,
    Before,
    After,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Options {
    pub symbol: Symbol,
    pub every: bool,
    pub padding: Padding,
    pub around: Option<(bool, bool)>,
    pub tab: usize,
}

const CANDIDATES: [Symbol; 7] = [
    Symbol::FatArrow,
    Symbol::Equals,
    Symbol::Colon,
    Symbol::ThinArrow,
    Symbol::SlashComment,
    Symbol::Comma,
    Symbol::HashComment,
];

impl Symbol {
    fn is_comment(&self) -> bool {
        matches!(self, Self::SlashComment | Self::HashComment)
    }
}

pub fn best_symbol(lines: &[&str]) -> Option<Symbol> {
    let count = |symbol: &Symbol| {
        lines
            .iter()
            .filter(|line| !find(line, symbol, false).is_empty())
            .count()
    };
    let rows = lines.iter().filter(|line| line.trim_start().starts_with('|')).count();
    if rows > 1 && rows * 2 > lines.len() {
        return Some(Symbol::Bar);
    }
    let mut best = None;
    let mut most = 1;
    for symbol in CANDIDATES {
        let found = count(&symbol);
        if found > most {
            most = found;
            best = Some(symbol);
        }
    }
    best
}

fn equals_at(line: &str, at: usize) -> (Option<Range<usize>>, usize) {
    let bytes = line.as_bytes();
    let run = bytes[at..].iter().take_while(|b| **b == b'=').count();
    let next = bytes.get(at + run).copied();
    let resume = at + run;
    if run > 1 || matches!(next, Some(b'>' | b'~')) {
        return (None, resume);
    }
    let before = &line[..at];
    const LONG: [&str; 11] = [">>>", "<<", ">>", "**", "//", "??", "||", "&&", "::", "..", "++"];
    if let Some(prefix) = LONG.iter().find(|p| before.ends_with(**p)) {
        return (Some(at - prefix.len()..resume), resume);
    }
    match before.bytes().next_back() {
        Some(b'!' | b'<' | b'>' | b'~') => (None, resume),
        Some(b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' | b'.' | b':' | b'?' | b'@') => {
            (Some(at - 1..resume), resume)
        }
        _ => (Some(at..resume), resume),
    }
}

fn is_comment_line(line: &str) -> bool {
    let text = line.trim_start();
    text == "#"
        || ["//", "/*", "# ", "-- ", "<!--"]
            .iter()
            .any(|start| text.starts_with(start))
}

pub fn find(line: &str, symbol: &Symbol, every: bool) -> Vec<Range<usize>> {
    let indent = indent_of(line).len();
    let mut found: Vec<(Range<usize>, usize)> = Vec::new();
    let free = matches!(symbol, Symbol::Spaces | Symbol::Text(_));
    if !free && !symbol.is_comment() && is_comment_line(line) {
        return Vec::new();
    }
    let bytes = line.as_bytes();
    let key = match symbol {
        Symbol::Equals | Symbol::FatArrow => b'=',
        Symbol::Colon => b':',
        Symbol::Comma => b',',
        Symbol::ThinArrow => b'-',
        Symbol::SlashComment => b'/',
        Symbol::HashComment => b'#',
        Symbol::Bar => b'|',
        Symbol::Spaces => b' ',
        Symbol::Text(text) => text.bytes().next().unwrap_or(b' '),
    };
    let second = match symbol {
        Symbol::FatArrow | Symbol::ThinArrow => Some(b'>'),
        Symbol::SlashComment => Some(b'/'),
        _ => None,
    };
    let present = match second {
        Some(second) => bytes.windows(2).any(|pair| pair[0] == key && pair[1] == second),
        None => *symbol == Symbol::Spaces || bytes.contains(&key),
    };
    if !present {
        return Vec::new();
    }
    let mut depth = 0usize;
    let mut at = indent;
    while at < bytes.len() {
        at = skip(bytes, at, |b| is_plain(b) && b != key);
        if at == bytes.len() {
            break;
        }
        if !every && !found.is_empty() && (*symbol != Symbol::Equals || found.iter().any(|(_, depth)| *depth == 0)) {
            break;
        }
        if let Symbol::Text(text) = symbol
            && !text.is_empty()
            && line[at..].starts_with(text.as_str())
        {
            found.push((at..at + text.len(), 0));
            at += text.len();
            continue;
        }
        let previous = at.checked_sub(1).map(|i| bytes[i]);
        let next = bytes.get(at + 1).copied();
        let blank_before = previous.is_none_or(|b| b == b' ' || b == b'\t');
        let mut hit = None;
        match bytes[at] {
            b'"' | b'\'' | b'`' => {
                if let Some(end) = string_end(line, at) {
                    at = end;
                    continue;
                }
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b' ' | b'\t' if *symbol == Symbol::Spaces => {
                let end = at + line[at..].len() - line[at..].trim_start_matches([' ', '\t']).len();
                if end < line.len() {
                    found.push((at..end, 0));
                }
                at = end;
                continue;
            }
            b'/' if next == Some(b'/') && !free => {
                if *symbol == Symbol::SlashComment && previous != Some(b':') && !line[..at].trim().is_empty() {
                    found.push((at..at + 2, 0));
                    break;
                }
                if blank_before && bytes.get(at + 2) != Some(&b'=') && previous != Some(b':') {
                    break;
                }
                at += 2;
                if bytes.get(at) != Some(&b'=') {
                    continue;
                }
            }
            b'#' if *symbol == Symbol::HashComment && blank_before && !line[..at].trim().is_empty() => {
                found.push((at..at + 1, 0));
                break;
            }
            _ => {}
        }
        match (bytes[at], symbol) {
            (b'=', Symbol::Equals) => {
                let (range, resume) = equals_at(line, at);
                found.extend(range.map(|range| (range, depth)));
                at = resume;
                continue;
            }
            (b'=', Symbol::FatArrow) | (b'-', Symbol::ThinArrow)
                if bytes.get(at + 1) == Some(&b'>') && previous != Some(bytes[at]) =>
            {
                hit = Some(at..at + 2);
            }
            (b':', Symbol::Colon) => {
                if matches!(next, Some(b':' | b'=')) || line[at..].starts_with("://") {
                    at += 2;
                    continue;
                }
                hit = Some(at..at + 1);
            }
            (b',', Symbol::Comma) => hit = Some(at..at + 1),
            (b'|', Symbol::Bar) => {
                if next == Some(b'|') {
                    at += 2;
                    continue;
                }
                hit = Some(at..at + 1);
            }
            _ => {}
        }
        if let Some(range) = hit {
            at = range.end;
            found.push((range, depth));
        } else {
            at += line[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    if !every && !found.is_empty() {
        let least = found.iter().map(|(_, depth)| *depth).min();
        found.retain(|(_, depth)| Some(*depth) == least);
        found.truncate(1);
    }
    found.into_iter().map(|(range, _)| range).collect()
}

struct Row<'a> {
    line: usize,
    cells: Vec<&'a str>,
    marks: Vec<&'a str>,
    out: String,
    width: usize,
}

impl Row<'_> {
    fn push(&mut self, text: &str, tab: usize) {
        self.width = width_from(text, self.width, tab);
        self.out.push_str(text);
    }

    fn pad(&mut self, column: usize) {
        let missing = column.saturating_sub(self.width);
        self.out.extend(std::iter::repeat_n(' ', missing));
        self.width += missing;
    }
}

pub fn align(lines: &[&str], options: &Options) -> Option<Vec<String>> {
    let mut result: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    let spaces = options.symbol == Symbol::Spaces;
    let comment = options.symbol.is_comment();
    let (mut space_before, mut space_after) = (comment, options.symbol == Symbol::Comma && !options.every);
    let mut rows = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let marks = find(line, &options.symbol, options.every);
        if marks.is_empty() {
            continue;
        }
        let mut row = Row {
            line: index,
            cells: Vec::new(),
            marks: Vec::new(),
            out: String::new(),
            width: 0,
        };
        let mut from = 0;
        for mark in marks {
            space_before |= line[from..mark.start].ends_with([' ', '\t']) && !line[..mark.start].trim().is_empty();
            space_after |= line[mark.end..].starts_with([' ', '\t']);
            row.cells.push(&line[from..mark.start]);
            row.marks.push(if spaces { "" } else { &line[mark.clone()] });
            from = mark.end;
        }
        row.cells.push(&line[from..]);
        rows.push(row);
    }
    if rows.len() < 2 && rows.iter().all(|row| row.marks.len() < 2) {
        return None;
    }
    if let Some((before, after)) = options.around {
        (space_before, space_after) = (before, after);
    }
    let after = match options.padding {
        Padding::Before => false,
        Padding::After => true,
        Padding::Automatic => match options.symbol {
            Symbol::Colon => !space_before,
            Symbol::Comma => true,
            _ => false,
        },
    };
    let (after, gap_before, gap_after) = match spaces {
        true => (true, 0, 1),
        false => (after, usize::from(space_before), usize::from(space_after)),
    };
    let tab = options.tab;
    for row in &mut rows {
        let first = row.cells[0].trim_end();
        let first = if first.is_empty() { row.cells[0] } else { first };
        row.push(first, tab);
    }
    let columns = rows.iter().map(|row| row.marks.len()).max().unwrap_or(0);
    let mut active: Vec<usize> = (0..rows.len()).collect();
    for column in 0..columns {
        active.retain(|index| rows[*index].marks.len() > column);
        let start = active.iter().map(|index| rows[*index].width).max().unwrap_or(0);
        let mark = |row: &Row| width_from(row.marks[column], 0, tab);
        let widest = active.iter().map(|index| mark(&rows[*index])).max().unwrap_or(0);
        for index in &active {
            let row = &mut rows[*index];
            let blank = row.out.trim().is_empty();
            if after {
                let to = row.width + if blank { 0 } else { gap_before };
                row.pad(to);
            } else {
                let to = start
                    + if start == 0 || blank && start == row.width {
                        0
                    } else {
                        gap_before
                    };
                row.pad(to + widest - mark(row));
            }
            let text = row.marks[column];
            row.push(text, tab);
        }
        let start = active.iter().map(|index| rows[*index].width).max().unwrap_or(0);
        for index in &active {
            let row = &mut rows[*index];
            let last = column + 1 == row.marks.len();
            let cell = row.cells[column + 1];
            if comment {
                row.out.push_str(cell);
                continue;
            }
            let text = if last {
                cell.trim_start_matches([' ', '\t'])
            } else {
                cell.trim_matches([' ', '\t'])
            };
            if text.is_empty() {
                continue;
            }
            let to = if after { start } else { row.width } + gap_after;
            row.pad(to);
            if last {
                row.out.push_str(text);
            } else {
                row.push(text, tab);
            }
        }
    }
    for row in rows {
        result[row.line] = row.out;
    }
    Some(result)
}

pub fn block_around(lines: &[&str], at: usize) -> Range<usize> {
    let Some(line) = lines.get(at).filter(|line| !line.trim().is_empty()) else {
        return at..at;
    };
    let indent = indent_of(line);
    let belongs = |line: &&&str| !line.trim().is_empty() && indent_of(line) == indent;
    let above = lines[..at].iter().rev().take_while(belongs).count();
    let below = lines[at..].iter().take_while(belongs).count();
    at - above..at + below
}

pub fn narrow(lines: &[&str], at: usize, symbol: &Symbol) -> Range<usize> {
    let has = |line: &&&str| !find(line, symbol, false).is_empty();
    if !lines.get(at).as_ref().is_some_and(has) {
        return 0..lines.len();
    }
    let above = lines[..at].iter().rev().take_while(has).count();
    let below = lines[at..].iter().take_while(has).count();
    at - above..at + below
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, symbol: Symbol, every: bool) -> String {
        let lines: Vec<&str> = text.lines().collect();
        let options = Options {
            symbol,
            every,
            padding: Padding::Automatic,
            around: None,
            tab: 4,
        };
        align(&lines, &options).map_or("none".into(), |lines| lines.join("\n"))
    }

    #[test]
    fn assignments_keep_comparisons_and_strings() {
        assert_eq!(
            run(
                "a = b == c\nlong += \"x = y\"\nif (a <= b)\nx := 1",
                Symbol::Equals,
                false
            ),
            "a     = b == c\nlong += \"x = y\"\nif (a <= b)\nx    := 1"
        );
        assert_eq!(find("f(a=1) = 2", &Symbol::Equals, false).first(), Some(&(7..8)));
        assert_eq!(find("a => b != c =~ d", &Symbol::Equals, true), []);
        assert_eq!(
            run("let x: &'a str = 1\nlet long: &'a T = 2", Symbol::Equals, false),
            "let x: &'a str  = 1\nlet long: &'a T = 2"
        );
    }

    #[test]
    fn colons_and_commas_pad_after() {
        assert_eq!(run("a: 1\nlong: 2", Symbol::Colon, false), "a:    1\nlong: 2");
        assert_eq!(run("a : 1\nlong : 2", Symbol::Colon, false), "a    : 1\nlong : 2");
        assert_eq!(
            run("1, 22, 3\n111, 2, \"a, b\"", Symbol::Comma, true),
            "1,   22, 3\n111, 2,  \"a, b\""
        );
        assert_eq!(find("std::x a := http://b", &Symbol::Colon, true), []);
    }

    #[test]
    fn comments_spaces_tables_and_wide_text() {
        assert_eq!(
            run("a; // x\n// = whole\nlong; //y", Symbol::SlashComment, false),
            "a;    // x\n// = whole\nlong; //y"
        );
        assert_eq!(
            run("#define A 1\n#define LONG  2", Symbol::Spaces, true),
            "#define A    1\n#define LONG 2"
        );
        assert_eq!(
            run("| a | b |\n| long | c |", Symbol::Bar, true),
            "| a    | b |\n| long | c |"
        );
        assert_eq!(run("日本 = 1\nabc = 2", Symbol::Equals, false), "日本 = 1\nabc  = 2");
        assert_eq!(
            run("\tab = 1\n    c = 2", Symbol::Equals, false),
            "\tab = 1\n    c  = 2"
        );
        assert_eq!(
            run("a -- b\nabc -- d", Symbol::Text("--".into()), false),
            "a   -- b\nabc -- d"
        );
    }

    #[test]
    fn automatic_choice() {
        assert_eq!(
            best_symbol(&["let a: i32 = 1;", "let b: i32 = 2;"]),
            Some(Symbol::Equals)
        );
        assert_eq!(best_symbol(&["1 => a = 2,", "2 => b,"]), Some(Symbol::FatArrow));
        assert_eq!(best_symbol(&["| a = b |", "| c |"]), Some(Symbol::Bar));
        assert_eq!(best_symbol(&["plain", ""]), None);
        assert_eq!(block_around(&["x", "", "a", "b", "  c"], 2), 2..4);
        assert_eq!(block_around(&[], 0), 0..0);
        assert_eq!(narrow(&["a = 1", "f()", "b = 1", "c = 2"], 3, &Symbol::Equals), 2..4);
    }

    #[test]
    fn odd_input_never_panics() {
        for text in [
            "",
            "'",
            "\"\\",
            "é='à",
            "//",
            "://",
            "= = =",
            "|",
            "\t",
            "日'本=",
            "a //= b\nc //= d",
        ] {
            for symbol in CANDIDATES
                .into_iter()
                .chain([Symbol::Bar, Symbol::Spaces, Symbol::Text("é".into())])
            {
                run(text, symbol.clone(), true);
                run(text, symbol, false);
            }
        }
    }
}
