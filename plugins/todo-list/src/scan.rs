use std::ops::Range;

pub const DEFAULT_TAGS: &str = "TODO, FIXME, HACK, NOTE, BUG, XXX";
const MAX_ITEMS: usize = 5000;
const MARKERS: [&str; 14] = [
    "//", "/*", "#", "--", "<!--", "{-", "(*", "\"\"\"", "'''", "::", "@", "=begin", "%", ";",
];

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Item {
    pub tag: usize,
    pub line: usize,
    pub range: Range<usize>,
    pub text: String,
}

pub fn parse_tags(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in text.split([',', ';', ' ']).map(str::trim).filter(|tag| !tag.is_empty()) {
        if !tags.iter().any(|known| known == tag) {
            tags.push(tag.to_owned());
        }
    }
    tags
}

fn in_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_comment(before: &str, language: &str) -> bool {
    let start = before.trim_start();
    if start.starts_with(['*', '%', ';', '\'', '"', '!', '|']) || start.to_ascii_lowercase().starts_with("rem ") {
        return true;
    }
    MARKERS.iter().any(|marker| match *marker {
        "//" => before.match_indices("//").any(|(at, _)| !before[..at].ends_with(':')),
        "@" => start.starts_with('@'),
        "%" => language.contains("tex") && before.contains('%'),
        ";" => {
            (language.contains("lisp") || matches!(language, "ini" | "assembly" | "clojure" | "scheme"))
                && before.contains(';')
        }
        marker => before.contains(marker),
    })
}

fn is_prose(language: &str) -> bool {
    matches!(
        language,
        "" | "text" | "markdown" | "asciidoc" | "restructuredtext" | "txt2tags" | "nfo" | "latex" | "tex"
    )
}

fn cut(text: &str, length: usize) -> &str {
    let mut end = text.len().min(length);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn clean(text: &str) -> String {
    let mut text = text.trim();
    for end in ["*/", "-->", "-}", "*)", "\"\"\"", "'''"] {
        text = text.strip_suffix(end).unwrap_or(text).trim_end();
    }
    cut(text, 200).to_owned()
}

struct Tags<'a> {
    names: &'a [String],
    initials: [bool; 256],
    language: &'a str,
}

impl Tags<'_> {
    fn at(&self, line: &str, at: usize) -> Option<usize> {
        let (before, rest) = (line.get(..at)?, line.get(at..)?);
        let known = |tag: &String| {
            rest.strip_prefix(tag.as_str())
                .is_some_and(|after| !after.starts_with(in_word))
        };
        let tag = self.names.iter().position(known)?;
        if before.ends_with(in_word) && rest.starts_with(in_word) {
            return None;
        }
        let after = rest[self.names[tag].len()..].trim_start();
        let labelled = after.starts_with([':', '(']);
        let first = before.bytes().all(|b| b" \t-*>[]#+".contains(&b));
        let wanted =
            is_comment(before, self.language) || labelled && first || is_prose(self.language) && (first || labelled);
        wanted.then_some(tag)
    }

    fn find(&self, line: &str) -> Option<(usize, usize)> {
        for (at, byte) in line.bytes().enumerate() {
            if self.initials[usize::from(byte)]
                && let Some(tag) = self.at(line, at)
            {
                return Some((tag, at));
            }
        }
        None
    }
}

pub fn scan(text: &str, names: &[String], language: &str) -> Vec<Item> {
    let mut found = Vec::new();
    let mut tags = Tags {
        names,
        initials: [false; 256],
        language,
    };
    let mut stops = [false; 256];
    for byte in names.iter().filter_map(|tag| tag.bytes().next()) {
        tags.initials[usize::from(byte)] = true;
        stops[usize::from(byte)] = true;
    }
    stops[usize::from(b'\n')] = true;
    stops[usize::from(b'\r')] = true;
    let bytes = text.as_bytes();
    let (mut at, mut start, mut line, mut hopeful) = (0, 0, 0, false);
    loop {
        while let Some(byte) = bytes.get(at)
            && !stops[usize::from(*byte)]
        {
            at += 1;
        }
        let byte = bytes.get(at).copied();
        if !matches!(byte, None | Some(b'\n' | b'\r')) {
            hopeful = true;
            at += 1;
            continue;
        }
        if std::mem::replace(&mut hopeful, false)
            && let Some((tag, place)) = tags.find(&text[start..at])
        {
            let from = start + place;
            found.push(Item {
                tag,
                line,
                range: from..start + text[start..at].trim_end().len(),
                text: clean(&text[from..at]),
            });
        }
        if byte.is_none() || found.len() >= MAX_ITEMS {
            return found;
        }
        at += if byte == Some(b'\r') && bytes.get(at + 1) == Some(&b'\n') {
            2
        } else {
            1
        };
        line += 1;
        start = at;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str, language: &str) -> Vec<(usize, String)> {
        let items = scan(text, &parse_tags(DEFAULT_TAGS), language);
        items.into_iter().map(|item| (item.line, item.text)).collect()
    }

    fn one(text: &str, language: &str) -> Option<String> {
        found(text, language).pop().map(|(_, text)| text)
    }

    #[test]
    fn finds_comments_only() {
        assert_eq!(
            found("a\r\nb // TODO: x è\r\n/* FIXME(me) y */\n", "rust"),
            [(1, "TODO: x è".to_owned()), (2, "FIXME(me) y".to_owned()),]
        );
        assert_eq!(one("let TODO = 1;", "rust"), None);
        assert_eq!(one("// METHOD TODOS autodoTODO", "rust"), None);
        assert_eq!(one("print(\"http://x TODO\")", "python"), None);
        assert_eq!(one("# HACK y", "python").as_deref(), Some("HACK y"));
        assert_eq!(
            one("   NOTE: inside a block", "c").as_deref(),
            Some("NOTE: inside a block")
        );
        assert_eq!(one("<!-- BUG x -->", "html").as_deref(), Some("BUG x"));
        assert_eq!(one("- [ ] TODO buy milk", "markdown").as_deref(), Some("TODO buy milk"));
        assert_eq!(one("See the TODO list", "text"), None);
        assert_eq!(one("-- XXX", "sql").as_deref(), Some("XXX"));
    }

    #[test]
    fn reads_tags_and_places() {
        assert_eq!(parse_tags(" A,B  A; è "), ["A", "B", "è"]);
        assert_eq!(parse_tags(""), Vec::<String>::new());
        let items = scan("x\n// è: y  \n", &parse_tags("è"), "c");
        assert_eq!((items[0].range.clone(), items[0].line), (5..10, 1));
        assert!(scan("TODO", &[], "text").is_empty());
    }
}
