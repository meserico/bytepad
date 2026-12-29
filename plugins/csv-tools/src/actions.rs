use crate::table::{Record, Table, is_quoted, quote, value};
use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Issue {
    Columns(usize),
    Quotes,
}

pub fn check(table: &Table) -> Vec<(usize, Issue)> {
    let usual = table.usual_width();
    let mut found = Vec::new();
    for (index, record) in table.records.iter().enumerate() {
        let count = table.fields(record).len();
        if record.bad_quotes {
            found.push((index, Issue::Quotes));
        } else if count != usual && !table.is_blank(record) {
            found.push((index, Issue::Columns(count)));
        }
    }
    found
}

fn is_wide(c: char) -> bool {
    matches!(u32::from(c),
        0x1100..=0x115f | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f
        | 0xff00..=0xff60 | 0xffe0..=0xffe6 | 0x1f300..=0x1f64f | 0x1f900..=0x1f9ff | 0x20000..=0x3fffd)
}

pub fn columns_of(text: &str) -> usize {
    if text.is_ascii() {
        return text.len();
    }
    text.chars().map(|c| 1 + usize::from(is_wide(c))).sum()
}

fn is_multiline(text: &str) -> bool {
    text.bytes().any(|b| matches!(b, b'\n' | b'\r'))
}

pub fn bare(cell: &str) -> &str {
    let bytes = cell.as_bytes();
    if bytes.first() != Some(&b' ') && bytes.last() != Some(&b' ') {
        return cell;
    }
    cell.trim_matches(' ')
}

pub fn align(table: &Table) -> String {
    let mut widths = vec![0; table.width()];
    let mut sizes = Vec::new();
    for record in &table.records {
        for (width, range) in widths.iter_mut().zip(table.fields(record)) {
            let cell = bare(&table.text[range.clone()]);
            let size = if is_multiline(cell) {
                usize::MAX
            } else {
                columns_of(cell)
            };
            sizes.push(size);
            if size != usize::MAX && size > *width {
                *width = size;
            }
        }
    }
    let blanks = " ".repeat(widths.iter().max().copied().unwrap_or(0));
    let mut sizes = sizes.into_iter();
    table.rewrite(|out, record| {
        let last = table.fields(record).len() - 1;
        for (column, (range, size)) in table.fields(record).iter().zip(&mut sizes).enumerate() {
            out.push_str(bare(&table.text[range.clone()]));
            if column < last {
                out.push_str(&blanks[..widths[column].saturating_sub(size)]);
                out.push(char::from(table.delimiter));
            }
        }
    })
}

fn join<'t>(out: &mut String, delimiter: u8, cells: impl Iterator<Item = &'t str>) {
    for (index, cell) in cells.enumerate() {
        if index > 0 {
            out.push(char::from(delimiter));
        }
        out.push_str(cell);
    }
}

pub fn unalign(table: &Table) -> String {
    table.rewrite(|out, record| {
        let cells = table
            .fields(record)
            .iter()
            .map(|range| bare(&table.text[range.clone()]));
        join(out, table.delimiter, cells);
    })
}

pub fn change_delimiter(table: &Table, delimiter: u8) -> String {
    table.rewrite(|out, record| {
        for (index, range) in table.fields(record).iter().enumerate() {
            if index > 0 {
                out.push(char::from(delimiter));
            }
            let raw = &table.text[range.clone()];
            if is_quoted(raw) || !raw.contains(char::from(delimiter)) {
                out.push_str(raw);
            } else {
                out.push_str(&quote(raw, delimiter));
            }
        }
    })
}

pub fn number(text: &str) -> Option<f64> {
    let kept = |c: &char| !matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\'' | '’' | '$' | '€' | '£' | '%');
    let text: String = text.chars().filter(kept).collect();
    let normal = match (text.rfind(','), text.rfind('.')) {
        (Some(comma), Some(dot)) if comma > dot => text.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => text.replace(',', ""),
        (Some(comma), None) => {
            let grouped = text.matches(',').count() > 1 || text.len() - comma == 4 && !text.starts_with("0,");
            text.replace(',', if grouped { "" } else { "." })
        }
        (None, Some(_)) if text.matches('.').count() > 1 => text.replace('.', ""),
        _ => text,
    };
    normal.parse().ok().filter(|n: &f64| n.is_finite())
}

pub struct Order {
    pub column: usize,
    pub numbers: bool,
    pub descending: bool,
}

pub fn sort(table: &Table, order: &Order, header: bool) -> String {
    let first = usize::from(header).min(table.records.len());
    let mut slots: Vec<&Record> = table.records[first..].iter().filter(|r| !table.is_blank(r)).collect();
    let places: Vec<usize> = slots.iter().map(|r| r.range.start).collect();
    let direct = |ordering: Ordering| if order.descending { ordering.reverse() } else { ordering };
    if order.numbers {
        let mut keys: Vec<_> = slots
            .iter()
            .map(|r| (number(&table.value(r, order.column)), *r))
            .collect();
        keys.sort_by(|(a, _), (b, _)| match (a, b) {
            (Some(a), Some(b)) => direct(a.total_cmp(b)),
            (a, b) => b.is_some().cmp(&a.is_some()),
        });
        slots = keys.into_iter().map(|(_, record)| record).collect();
    } else {
        let key = |r: &Record| table.value(r, order.column).trim().to_lowercase();
        let mut keys: Vec<_> = slots.iter().map(|r| (key(r), *r)).collect();
        keys.sort_by(|(a, _), (b, _)| a.is_empty().cmp(&b.is_empty()).then_with(|| direct(a.cmp(b))));
        slots = keys.into_iter().map(|(_, record)| record).collect();
    }
    let mut next = places.iter().zip(slots).peekable();
    table.rewrite(|out, record| {
        let source = match next.next_if(|(place, _)| **place == record.range.start) {
            Some((_, source)) => source,
            None => record,
        };
        out.push_str(&table.text[source.range.clone()]);
    })
}

pub fn keep_columns(table: &Table, keep: impl Fn(usize) -> bool) -> String {
    table.rewrite(|out, record| {
        let cells = table
            .fields(record)
            .iter()
            .enumerate()
            .filter(|(column, _)| keep(*column));
        join(out, table.delimiter, cells.map(|(_, range)| &table.text[range.clone()]));
    })
}

pub fn names(table: &Table, first: Option<&Record>, generic: impl Fn(usize) -> String) -> Vec<String> {
    let mut used = std::collections::HashSet::new();
    let mut names = Vec::new();
    for column in 0..table.width() {
        let found = first.map(|record| value(table.raw(record, column)).trim().to_owned());
        let base = found
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| generic(column + 1));
        let mut name = base.clone();
        let mut copy = 2;
        while !used.insert(name.clone()) {
            name = format!("{base}_{copy}");
            copy += 1;
        }
        names.push(name);
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> Table<'_> {
        Table::parse(text, b',')
    }

    #[test]
    fn aligns_and_restores() {
        let text = "id,name,x\n1,\"a, b\",2\r\n100,日本,\n\n";
        let aligned = align(&table(text));
        assert_eq!(aligned, "id ,name  ,x\n1  ,\"a, b\",2\r\n100,日本  ,\n\n");
        assert_eq!(align(&table(&aligned)), aligned);
        assert_eq!(unalign(&table(&aligned)), text);
        assert_eq!(align(&table("")), "");
    }

    #[test]
    fn checks_rows() {
        let found = check(&table("a,b\n1\n\n1,2\n\"x\"y,2\n"));
        assert_eq!(found, [(1, Issue::Columns(1)), (4, Issue::Quotes)]);
    }

    #[test]
    fn changes_the_delimiter() {
        let text = "a,\"b,c\",d;e\n";
        let changed = change_delimiter(&table(text), b';');
        assert_eq!(changed, "a;\"b,c\";\"d;e\"\n");
    }

    #[test]
    fn sorts_rows_and_keeps_the_header() {
        let text = "n,v\nb,10\na,9\n,x\nC,\"1,5\"";
        let by = |column, numbers, descending| {
            let order = Order {
                column,
                numbers,
                descending,
            };
            sort(&table(text), &order, true)
        };
        assert_eq!(by(0, false, false), "n,v\na,9\nb,10\nC,\"1,5\"\n,x");
        assert_eq!(by(1, true, false), "n,v\nC,\"1,5\"\na,9\nb,10\n,x");
        assert_eq!(by(1, true, true), "n,v\nb,10\na,9\nC,\"1,5\"\n,x");
        assert_eq!(by(7, true, true), text);
    }

    #[test]
    fn reads_numbers_as_people_write_them() {
        assert_eq!(number("1.234,56"), Some(1234.56));
        assert_eq!(number("1,234.56"), Some(1234.56));
        assert_eq!(number("€ 1,5"), Some(1.5));
        assert_eq!(number("1,234"), Some(1234.0));
        assert_eq!(number("-3"), Some(-3.0));
        assert_eq!(number("abc"), None);
        assert_eq!(number(""), None);
    }

    #[test]
    fn keeps_and_names_columns() {
        assert_eq!(keep_columns(&table("a,b,c\n1,2\n"), |c| c != 1), "a,c\n1\n");
        let source = table("a,a,\"\"\n1,2,3,4\n");
        let names = names(&source, source.records.first(), |n| format!("c{n}"));
        assert_eq!(names, ["a", "a_2", "c3", "c4"]);
    }
}
