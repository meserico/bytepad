use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Escape {
    Backslash,
    Double,
    Json,
    Csv,
}

#[derive(Clone, Debug)]
pub struct Style {
    pub quote: Option<char>,
    pub escape: Escape,
    pub bare_numbers: bool,
    pub separator: String,
    pub before: String,
    pub after: String,
    pub item_before: String,
    pub item_after: String,
    pub per_line: usize,
    pub indent: String,
}

pub fn is_number(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    let numeric = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    numeric(whole) && numeric(fraction) && (whole == "0" || !whole.starts_with('0'))
}

pub struct Cleaning {
    pub trim: bool,
    pub skip_empty: bool,
    pub unique: bool,
    pub sort: bool,
}

pub fn clean(mut items: Vec<String>, how: &Cleaning) -> Vec<String> {
    if how.trim {
        items.iter_mut().for_each(|item| *item = item.trim().to_owned());
    }
    if how.skip_empty {
        items.retain(|item| !item.trim().is_empty());
    }
    if how.unique {
        let mut seen = HashSet::new();
        items.retain(|item| seen.insert(item.clone()));
    }
    if how.sort {
        if items.iter().all(|item| is_number(item)) {
            items.sort_by(|a, b| {
                let value = |text: &String| text.parse::<f64>().unwrap_or(0.0);
                value(a).total_cmp(&value(b))
            });
        } else {
            items.sort_by_cached_key(|item| (item.to_lowercase(), item.clone()));
        }
    }
    items
}

impl Style {
    fn write(&self, item: &str) -> String {
        let bare = self.bare_numbers && is_number(item);
        let quoted = match (self.quote, self.escape) {
            (None, _) => item.to_owned(),
            _ if bare => item.to_owned(),
            (_, Escape::Json) => serde_json::to_string(item).unwrap_or_default(),
            (Some(quote), Escape::Csv) => {
                let special = item.contains([quote, '\n', '\r']) || item.contains(self.separator.as_str());
                match special || item.trim() != item {
                    true => format!("{quote}{}{quote}", item.replace(quote, &format!("{quote}{quote}"))),
                    false => item.to_owned(),
                }
            }
            (Some(quote), Escape::Double) => {
                format!("{quote}{}{quote}", item.replace(quote, &format!("{quote}{quote}")))
            }
            (Some(quote), _) => {
                let text = item.replace('\\', "\\\\").replace(quote, &format!("\\{quote}"));
                format!("{quote}{text}{quote}")
            }
        };
        format!("{}{quoted}{}", self.item_before, self.item_after)
    }

    pub fn build(&self, items: &[String]) -> String {
        let written: Vec<String> = items.iter().map(|item| self.write(item)).collect();
        if self.per_line == 0 {
            return format!("{}{}{}", self.before, written.join(&self.separator), self.after);
        }
        let framed = !self.before.is_empty() || !self.after.is_empty();
        let indent = if framed { self.indent.as_str() } else { "" };
        let rows: Vec<String> = written
            .chunks(self.per_line)
            .map(|row| format!("{indent}{}", row.join(&self.separator)))
            .collect();
        let body = rows.join(&format!("{}\n", self.separator.trim_end_matches(' ')));
        if framed {
            format!("{}\n{body}\n{}", self.before, self.after)
        } else {
            body
        }
    }
}

fn unwrap(text: &str) -> &str {
    let text = text.trim().trim_end_matches(';').trim_end();
    let Some(open) = text.find(['(', '[', '{']) else {
        return text;
    };
    let lead = &text[..open];
    if lead.contains(['"', '\'', '`', ',', ';', '\n', '\t', '|']) {
        return text;
    }
    let mut depth = 0usize;
    let mut quote = None;
    let mut escaped = false;
    for (at, c) in text[open..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, c) {
            (Some(_), '\\') => escaped = true,
            (Some(open), _) if open == c => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'' | '`') => quote = Some(c),
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let end = open + at;
                    return if end + 1 == text.len() {
                        text[open + 1..end].trim()
                    } else {
                        text
                    };
                }
            }
            _ => {}
        }
    }
    text
}

fn is_free(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') || !c.is_ascii()
}

fn walk(text: &str, mut is_separator: impl FnMut(usize, char) -> bool) {
    let (mut depth, mut quote, mut escaped, mut blank) = (0usize, None, false, true);
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if escaped {
            escaped = false;
            continue;
        }
        if is_free(c) {
            blank = false;
            while chars.next_if(|(_, c)| is_free(*c)).is_some() {}
            continue;
        }
        match quote {
            Some(_) if c == '\\' => escaped = true,
            Some(open) if c == open => {
                if chars.next_if(|(_, next)| *next == open).is_none() {
                    quote = None;
                }
            }
            Some(_) => {}
            None if depth == 0 && is_separator(at, c) => blank = true,
            None => {
                match c {
                    '"' | '\'' | '`' if blank => quote = Some(c),
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                blank &= c.is_whitespace();
            }
        }
    }
}

fn cut(text: &str, separator: impl Fn(char) -> bool) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    walk(text, |at, c| {
        let hit = separator(c);
        if hit {
            found.push(&text[start..at]);
            start = at + c.len_utf8();
        }
        hit
    });
    found.push(&text[start..]);
    found
}

fn unquote(item: &str) -> String {
    let item = item.trim();
    let Some(quote) = item.chars().next().filter(|c| matches!(c, '"' | '\'' | '`')) else {
        return item.to_owned();
    };
    let Some(inside) = item[1..].strip_suffix(quote) else {
        return item.to_owned();
    };
    let mut out = String::with_capacity(inside.len());
    let mut chars = inside.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(next) if c == '\\' && (*next == '\\' || *next == quote) || c == quote && *next == quote => {
                out.push(*next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

pub fn parse(text: &str) -> Vec<String> {
    let inside = unwrap(text);
    const SEPARATORS: [char; 5] = [',', ';', '\t', '|', '\n'];
    let mut counts = [0usize; 5];
    walk(inside, |_, c| {
        let index = SEPARATORS.iter().position(|separator| *separator == c);
        index.map(|index| counts[index] += 1).is_some()
    });
    let mut chosen = None;
    for (index, count) in counts.into_iter().enumerate().filter(|(_, count)| *count > 0) {
        if chosen.is_none_or(|best: usize| index < 4 && count > counts[best]) {
            chosen = Some(index);
        }
    }
    let best = match chosen {
        Some(index) => cut(inside, |c| c == SEPARATORS[index]),
        None => {
            let mut words = cut(inside, char::is_whitespace);
            words.retain(|item| !item.is_empty());
            words
        }
    };
    let mut items: Vec<String> = best.into_iter().map(unquote).collect();
    if items.last().is_some_and(String::is_empty) {
        items.pop();
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(quote: Option<char>, escape: Escape) -> Style {
        Style {
            quote,
            escape,
            bare_numbers: true,
            separator: ", ".into(),
            before: "(".into(),
            after: ")".into(),
            item_before: String::new(),
            item_after: String::new(),
            per_line: 0,
            indent: "  ".into(),
        }
    }

    fn items(list: &[&str]) -> Vec<String> {
        list.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn writes_and_escapes() {
        let list = items(&["O'Neil", "12", "007", "-1.5", "è\\"]);
        assert_eq!(
            style(Some('\''), Escape::Double).build(&list),
            "('O''Neil', 12, '007', -1.5, 'è\\')"
        );
        assert_eq!(
            style(Some('\''), Escape::Backslash).build(&list),
            r"('O\'Neil', 12, '007', -1.5, 'è\\')"
        );
        assert_eq!(
            style(Some('"'), Escape::Json).build(&items(&["a\"b", "\t"])),
            r#"("a\"b", "\t")"#
        );
        let csv = Style {
            separator: ",".into(),
            before: String::new(),
            after: String::new(),
            ..style(Some('"'), Escape::Csv)
        };
        assert_eq!(
            csv.build(&items(&["a", "b,c", "d\"e", " f"])),
            "a,\"b,c\",\"d\"\"e\",\" f\""
        );
        let rows = Style {
            per_line: 2,
            ..style(None, Escape::Double)
        };
        assert_eq!(rows.build(&items(&["a", "b", "c"])), "(\n  a, b,\n  c\n)");
        assert_eq!(rows.build(&[]), "(\n\n)");
    }

    #[test]
    fn cleans_items() {
        let how = Cleaning {
            trim: true,
            skip_empty: true,
            unique: true,
            sort: true,
        };
        assert_eq!(clean(items(&[" b", "", "a", "b ", "C"]), &how), ["a", "b", "C"]);
        assert_eq!(clean(items(&["10", "9", "-1"]), &how), ["-1", "9", "10"]);
    }

    #[test]
    fn reads_lists_back() {
        assert_eq!(parse("WHERE id IN ('O''Neil', 12, 'a, b');"), ["O'Neil", "12", "a, b"]);
        assert_eq!(parse("x = [\n  \"a\\\"b\",\n  f(1, 2),\n]"), ["a\"b", "f(1, 2)"]);
        assert_eq!(parse("a;b,c;d"), ["a", "b,c", "d"]);
        assert_eq!(parse("don't, stop"), ["don't", "stop"]);
        assert_eq!(parse("f(a), g(b)"), ["f(a)", "g(b)"]);
        assert_eq!(parse("a b  'c d'"), ["a", "b", "c d"]);
        for odd in ["", "(", ")", "'", "\"\\", "(')", "é", "'é", "[]", ",", "\\"] {
            parse(odd);
        }
        assert!(parse("[]").is_empty());
    }
}
