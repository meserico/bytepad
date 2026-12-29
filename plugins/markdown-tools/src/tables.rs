use crate::scan::{Change, Line, lines};

const SAMPLE: usize = 100;

fn char_width(c: char) -> usize {
    match u32::from(c) {
        0x300..=0x36f
        | 0x483..=0x489
        | 0x591..=0x5bd
        | 0x610..=0x61a
        | 0x64b..=0x65f
        | 0x200b..=0x200f
        | 0x20d0..=0x20f0
        | 0xfe00..=0xfe0f
        | 0xfeff
        | 0x1f3fb..=0x1f3ff => 0,
        0x1100..=0x115f
        | 0x231a..=0x231b
        | 0x23e9..=0x23ec
        | 0x2705
        | 0x274c
        | 0x2728
        | 0x2753..=0x2755
        | 0x2795..=0x2797
        | 0x2b50
        | 0x2b55
        | 0x2e80..=0x303e
        | 0x3041..=0xa4cf
        | 0xac00..=0xd7a3
        | 0xf900..=0xfaff
        | 0xfe30..=0xfe6f
        | 0xff00..=0xff60
        | 0xffe0..=0xffe6
        | 0x1f300..=0x1f64f
        | 0x1f680..=0x1f6ff
        | 0x1f900..=0x1f9ff
        | 0x1fa70..=0x1faff
        | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

fn width(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.chars().map(char_width).sum()
    }
}

fn cells(line: &str) -> Vec<&str> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut cells = Vec::new();
    let mut start = 0;
    let mut escaped = false;
    for (at, c) in line.char_indices() {
        if c == '|' && !escaped {
            cells.push(line[start..at].trim());
            start = at + 1;
        }
        escaped = c == '\\' && !escaped;
    }
    if start < line.len() {
        cells.push(line[start..].trim());
    }
    cells
}

fn is_rule(cell: &str) -> bool {
    let dashes = cell.strip_prefix(':').unwrap_or(cell);
    let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
    !dashes.is_empty() && dashes.bytes().all(|b| b == b'-')
}

fn split_prefix(line: &str) -> (&str, &str) {
    line.split_at(line.len() - line.trim_start_matches([' ', '\t', '>']).len())
}

fn row(cells: &[&str], widths: &[usize], rules: &[(bool, bool)]) -> String {
    let mut text = String::from("|");
    for (index, width_wanted) in widths.iter().enumerate() {
        let cell = cells.get(index).copied().unwrap_or_default();
        let room = width_wanted.saturating_sub(width(cell));
        let left = match rules[index] {
            (true, true) => room / 2,
            (false, true) => room,
            _ => 0,
        };
        text.extend(std::iter::repeat_n(' ', left + 1));
        text.push_str(cell);
        text.extend(std::iter::repeat_n(' ', room - left + 1));
        text.push('|');
    }
    for cell in cells.iter().skip(widths.len()) {
        text.push_str(&format!(" {cell} |"));
    }
    text
}

fn table(rows: &[Line], eol: &str) -> String {
    let prefix = split_prefix(rows[0].text).0;
    let rows: Vec<Vec<&str>> = rows.iter().map(|line| cells(split_prefix(line.text).1)).collect();
    let rules: Vec<(bool, bool)> = rows[1].iter().map(|c| (c.starts_with(':'), c.ends_with(':'))).collect();
    let mut widths = vec![3; rules.len()];
    for (index, cells) in rows.iter().enumerate() {
        for (known, cell) in widths.iter_mut().zip(cells).filter(|_| index != 1) {
            *known = (*known).max(width(cell));
        }
    }
    let rule = |(index, (left, right)): (usize, &(bool, bool))| {
        let ends = usize::from(*left) + usize::from(*right);
        let (a, b) = (if *left { ":" } else { "" }, if *right { ":" } else { "" });
        format!(" {a}{}{b} |", "-".repeat(widths[index] - ends))
    };
    let mut text = Vec::with_capacity(rows.len());
    for (index, cells) in rows.iter().enumerate() {
        let made = if index == 1 {
            format!("|{}", rules.iter().enumerate().map(rule).collect::<String>())
        } else {
            row(cells, &widths, &rules)
        };
        text.push(format!("{prefix}{made}"));
    }
    text.join(eol)
}

pub fn format(text: &str, eol: &str) -> Vec<Change> {
    let lines = lines(text);
    let is_row = |line: &Line| !line.code && line.text.contains('|');
    let mut changes = Vec::new();
    let mut at = 0;
    while at + 1 < lines.len() {
        let starts = is_row(&lines[at]) && is_row(&lines[at + 1]) && {
            let rule = cells(split_prefix(lines[at + 1].text).1);
            rule.iter().all(|cell| is_rule(cell)) && rule.len() == cells(split_prefix(lines[at].text).1).len()
        };
        if !starts {
            at += 1;
            continue;
        }
        let end = (at + 2..lines.len())
            .find(|index| !is_row(&lines[*index]))
            .unwrap_or(lines.len());
        let range = lines[at].start..lines[end - 1].range().end;
        let made = table(&lines[at..end], eol);
        if made != text[range.clone()] {
            changes.push((range, made));
        }
        at = end;
    }
    changes
}

pub fn build(rows: &[Vec<String>], eol: &str) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let line = |cells: &[String]| {
        let cells = (0..columns).map(|index| cells.get(index).map_or("", String::as_str));
        format!("| {} |", cells.collect::<Vec<_>>().join(" | "))
    };
    let mut text = Vec::with_capacity(rows.len() + 1);
    for (index, cells) in rows.iter().enumerate() {
        text.push(line(cells));
        if index == 0 {
            text.push(format!("|{}", " --- |".repeat(columns)));
        }
    }
    let text = text.join("\n");
    table(&lines(&text), eol)
}

fn records(text: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.next_if_eq(&'"').is_some() => field.push('"'),
            '"' if quoted => quoted = false,
            '"' if field.trim().is_empty() => {
                field.clear();
                quoted = true;
            }
            '\r' => {}
            '\n' if quoted => field.push_str("<br>"),
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            c if c == delimiter && !quoted => row.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|row| row.iter().any(|cell| !cell.trim().is_empty()));
    for cell in rows.iter_mut().flatten() {
        *cell = cell.trim().replace('|', "\\|");
    }
    rows
}

pub fn convert(text: &str, eol: &str) -> Option<String> {
    let sample = text.match_indices('\n').nth(SAMPLE).map_or(text, |(at, _)| &text[..at]);
    let mut best: Option<(usize, char)> = None;
    for delimiter in ['\t', ';', ',', '|'] {
        let rows = records(sample, delimiter);
        let Some(columns) = rows.first().map(Vec::len).filter(|columns| *columns > 1) else {
            continue;
        };
        let even = rows.iter().filter(|row| row.len() == columns).count() * 1000 / rows.len();
        if best.is_none_or(|(score, _)| even > score) {
            best = Some((even, delimiter));
        }
    }
    best.map(|(_, delimiter)| build(&records(text, delimiter), eol))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_every_kind_of_cell() {
        let text = "a | b|c\n:-|:-:|--:\n日本|x\\|y|1\né|longer|22|extra\n\n```\na|b\n-|-\n```\n";
        let changes = format(text, "\n");
        assert_eq!(changes.len(), 1);
        assert_eq!(
            changes[0].1,
            "| a    |   b    |   c |\n| :--- | :----: | --: |\n| 日本 |  x\\|y  |   1 |\n| é    | longer |  22 | extra |"
        );
        assert!(format(&changes[0].1, "\n").is_empty());
        assert!(format("a|b\nno", "\n").is_empty());
        assert!(format("|\n|", "\n").is_empty());
    }

    #[test]
    fn converts_separated_values() {
        assert_eq!(
            convert("a;b\r\n1,5;\"x;\"\"y\"\r\n", "\n").unwrap(),
            "| a   | b    |\n| --- | ---- |\n| 1,5 | x;\"y |"
        );
        assert_eq!(
            convert("a\tb|c\n1", "\n").unwrap(),
            "| a   | b\\|c |\n| --- | ---- |\n| 1   |      |"
        );
        assert_eq!(convert("plain", "\n"), None);
        assert_eq!(convert("", "\n"), None);
    }
}
