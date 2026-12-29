use std::borrow::Cow;

use crate::{
    actions::columns_of,
    table::{Record, Table, is_quoted},
};

const WIDEST: usize = 80;

fn is_number(text: &str) -> bool {
    let body = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = body.split_once('.').map_or((body, None), |(a, b)| (a, Some(b)));
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let zeros = whole.len() > 1 && whole.starts_with('0');
    digits(whole) && !zeros && fraction.is_none_or(digits) && body.len() <= 16
}

fn json_text(out: &mut String, text: &str) {
    out.push('"');
    if text.bytes().all(|b| b >= b' ' && !matches!(b, b'"' | b'\\')) {
        out.push_str(text);
    } else {
        escape(out, text);
    }
    out.push('"');
}

#[inline(never)]
fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
}

fn json_value(out: &mut String, table: &Table, record: &Record, column: usize) {
    let value = table.value(record, column);
    let plain = !is_quoted(table.raw(record, column));
    if plain && (is_number(&value) || matches!(&*value, "true" | "false" | "null")) {
        out.push_str(&value);
    } else {
        json_text(out, &value);
    }
}

fn rows<'t, 'a>(table: &'t Table<'a>, header: bool) -> impl Iterator<Item = &'t Record> + use<'t, 'a> {
    let rows = table.records.iter().skip(usize::from(header));
    rows.filter(|record| !table.is_blank(record))
}

pub fn json(table: &Table, names: Option<&[String]>, header: bool) -> String {
    let mut out = String::from("[");
    for (index, record) in rows(table, header).enumerate() {
        out.push_str(if index > 0 { ",\n  " } else { "\n  " });
        out.push(if names.is_some() { '{' } else { '[' });
        let count = table.fields(record).len();
        for column in 0..count {
            if column > 0 {
                out.push(',');
            }
            if let Some(names) = names {
                out.push_str("\n    ");
                json_text(&mut out, &names[column]);
                out.push_str(": ");
            } else if column > 0 {
                out.push(' ');
            }
            json_value(&mut out, table, record, column);
        }
        out.push_str(if names.is_some() { "\n  }" } else { "]" });
    }
    out.push_str(if out.len() > 1 { "\n]\n" } else { "]\n" });
    out
}

fn clean(text: &str) -> Cow<'_, str> {
    let text = text.trim();
    if !text.bytes().any(|b| matches!(b, b'\\' | b'|' | b'\n' | b'\r')) {
        return Cow::Borrowed(text);
    }
    let text = text.replace('\\', "\\\\").replace('|', "\\|");
    Cow::Owned(text.replace("\r\n", "<br>").replace(['\n', '\r'], "<br>"))
}

fn markdown_row(out: &mut String, cells: impl Iterator<Item = (usize, usize)>, texts: impl Fn(&mut String, usize)) {
    let blanks = " ".repeat(WIDEST);
    out.push('|');
    for (column, padding) in cells {
        out.push(' ');
        texts(out, column);
        out.push_str(&blanks[..padding]);
        out.push_str(" |");
    }
    out.push('\n');
}

pub fn markdown(table: &Table, names: &[String], header: bool) -> String {
    let names: Vec<Cow<str>> = names.iter().map(|name| clean(name)).collect();
    let mut widths: Vec<usize> = names.iter().map(|name| columns_of(name).max(3)).collect();
    let mut sizes = Vec::with_capacity(table.cells());
    for record in rows(table, header) {
        for (column, width) in widths.iter_mut().enumerate() {
            let size = columns_of(&clean(&table.value(record, column)));
            *width = size.max(*width);
            sizes.push(size);
        }
    }
    widths.iter_mut().for_each(|width| *width = (*width).min(WIDEST));
    let mut out = String::with_capacity(table.text.len() * 2);
    let title = |column: usize| (column, widths[column].saturating_sub(columns_of(&names[column])));
    markdown_row(&mut out, (0..names.len()).map(title), |out, column| {
        out.push_str(&names[column])
    });
    let rule = |out: &mut String, column: usize| out.push_str(&"-".repeat(widths[column]));
    markdown_row(&mut out, (0..names.len()).map(|column| (column, 0)), rule);
    let mut sizes = sizes.into_iter();
    for record in rows(table, header) {
        let cells = widths.iter().zip(&mut sizes).enumerate();
        let cells = cells.map(|(column, (width, size))| (column, width.saturating_sub(size)));
        markdown_row(&mut out, cells, |out, column| {
            out.push_str(&clean(&table.value(record, column)))
        });
    }
    out
}

fn identifier(name: &str) -> String {
    let plain = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    match plain {
        true => name.to_owned(),
        false => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

pub fn sql(table: &Table, names: &[String], header: bool, target: &str) -> String {
    let target: Vec<String> = target.split('.').map(|part| identifier(part.trim())).collect();
    let columns: Vec<String> = names.iter().map(|name| identifier(name)).collect();
    let start = format!("INSERT INTO {} ({}) VALUES (", target.join("."), columns.join(", "));
    let mut out = String::new();
    for record in rows(table, header) {
        out.push_str(&start);
        for column in 0..names.len() {
            if column > 0 {
                out.push_str(", ");
            }
            let value = table.value(record, column);
            let quoted = is_quoted(table.raw(record, column));
            if value.is_empty() && !quoted {
                out.push_str("NULL");
            } else if !quoted && is_number(&value) {
                out.push_str(&value);
            } else {
                out.push('\'');
                if value.contains('\'') {
                    out.push_str(&value.replace('\'', "''"));
                } else {
                    out.push_str(&value);
                }
                out.push('\'');
            }
        }
        out.push_str(");\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "id,full name,note\n1,\"O'Neil\",\n007,b|c,\"x\ny\"\n";

    fn names() -> Vec<String> {
        ["id", "full name", "note"].map(String::from).to_vec()
    }

    #[test]
    fn writes_json() {
        let table = Table::parse(TEXT, b',');
        let expected = "[\n  {\n    \"id\": 1,\n    \"full name\": \"O'Neil\",\n    \"note\": \"\"\n  },\n  \
                        {\n    \"id\": \"007\",\n    \"full name\": \"b|c\",\n    \"note\": \"x\\ny\"\n  }\n]\n";
        assert_eq!(json(&table, Some(&names()), true), expected);
        assert_eq!(json(&Table::parse("1,a\n", b','), None, false), "[\n  [1, \"a\"]\n]\n");
        assert_eq!(json(&Table::parse("", b','), None, false), "[]\n");
    }

    #[test]
    fn writes_markdown() {
        let table = Table::parse(TEXT, b',');
        let expected = "| id  | full name | note   |\n| --- | --------- | ------ |\n\
                        | 1   | O'Neil    |        |\n| 007 | b\\|c      | x<br>y |\n";
        assert_eq!(markdown(&table, &names(), true), expected);
    }

    #[test]
    fn writes_sql() {
        let table = Table::parse(TEXT, b',');
        let expected = "INSERT INTO s.\"my t\" (id, \"full name\", note) VALUES (1, 'O''Neil', NULL);\n\
                        INSERT INTO s.\"my t\" (id, \"full name\", note) VALUES ('007', 'b|c', 'x\ny');\n";
        assert_eq!(sql(&table, &names(), true, "s.my t"), expected);
    }
}
