use std::collections::HashMap;

use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::definition::{
    BlockComment, CommentPosition, FoldPair, KeywordGroup, LanguageDef, RuleDef, StringDef,
};
use crate::{Style, SyntaxError};

const KEYWORD_STYLES: [Style; 8] = [
    Style::Keyword,
    Style::Keyword2,
    Style::Type,
    Style::Builtin,
    Style::User1,
    Style::User2,
    Style::User3,
    Style::User4,
];
const DELIMITER_STYLES: [Style; 8] = [
    Style::String,
    Style::Character,
    Style::Preprocessor,
    Style::Variable,
    Style::User1,
    Style::User2,
    Style::User3,
    Style::User4,
];
const END_OF_LINE: &str = "((EOL))";

#[derive(Default)]
struct Imported {
    name: String,
    extensions: String,
    ignore_case: bool,
    line_comment_position: u8,
    prefixes: [bool; 8],
    lists: HashMap<String, String>,
}

fn xml_error(error: impl ToString) -> SyntaxError {
    SyntaxError::Xml(error.to_string())
}

fn attributes(element: &BytesStart) -> Result<HashMap<String, String>, SyntaxError> {
    element
        .attributes()
        .map(|attribute| {
            let attribute = attribute.map_err(xml_error)?;
            let key = attribute.key.as_ref().to_owned();
            let value = attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(xml_error)?;
            Ok((key, value.into_owned()))
        })
        .collect()
}

fn resolve_reference(reference: &BytesRef) -> Result<String, SyntaxError> {
    if let Some(c) = reference.resolve_char_ref().map_err(xml_error)? {
        return Ok(c.to_string());
    }
    let name: &str = reference;
    let resolved = quick_xml::escape::resolve_predefined_entity(name);
    Ok(resolved.unwrap_or_default().to_owned())
}

pub fn import_udl_xml(xml: &str) -> Result<Vec<LanguageDef>, SyntaxError> {
    let mut reader = Reader::from_str(xml.trim_start_matches('\u{feff}'));
    let mut languages = Vec::new();
    let mut current: Option<Imported> = None;
    let mut list: Option<String> = None;
    let mut text = String::new();
    loop {
        match reader.read_event().map_err(xml_error)? {
            Event::Start(element) => {
                read_element(&element, &mut current, &mut list)?;
                text.clear();
            }
            Event::Empty(element) => {
                read_element(&element, &mut current, &mut list)?;
                list = None;
            }
            Event::Text(content) if list.is_some() => text.push_str(&content),
            Event::CData(content) if list.is_some() => text.push_str(&content),
            Event::GeneralRef(reference) if list.is_some() => {
                text.push_str(&resolve_reference(&reference)?);
            }
            Event::End(element) => match element.name().as_ref() {
                "Keywords" => {
                    if let (Some(language), Some(name)) = (&mut current, list.take()) {
                        language.lists.insert(name, std::mem::take(&mut text));
                    }
                }
                "UserLang" => languages.extend(current.take().map(Imported::build)),
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    if languages.is_empty() {
        return Err(SyntaxError::NoLanguage);
    }
    Ok(languages)
}

fn read_element(
    element: &BytesStart,
    current: &mut Option<Imported>,
    list: &mut Option<String>,
) -> Result<(), SyntaxError> {
    let name = element.name();
    if name.as_ref() == "UserLang" {
        let mut attributes = attributes(element)?;
        *current = Some(Imported {
            name: attributes.remove("name").unwrap_or_default(),
            extensions: attributes.remove("ext").unwrap_or_default(),
            ..Imported::default()
        });
        return Ok(());
    }
    let Some(language) = current else {
        return Ok(());
    };
    match name.as_ref() {
        "Global" => {
            let attributes = attributes(element)?;
            language.ignore_case = attributes
                .get("caseIgnored")
                .is_some_and(|value| value == "yes");
            language.line_comment_position = attributes
                .get("forcePureLC")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
        }
        "Prefix" => {
            let attributes = attributes(element)?;
            for (index, prefix) in language.prefixes.iter_mut().enumerate() {
                let number = index + 1;
                *prefix = [format!("Keywords{number}"), format!("words{number}")]
                    .iter()
                    .any(|key| attributes.get(key).is_some_and(|value| value == "yes"));
            }
        }
        "Keywords" => *list = attributes(element)?.remove("name"),
        _ => {}
    }
    Ok(())
}

fn split_quoted(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    for c in text.chars() {
        match quote {
            Some(open) if c == open => {
                quote = None;
                words.push(std::mem::take(&mut word));
            }
            None if word.is_empty() && matches!(c, '"' | '\'') => quote = Some(c),
            None if c.is_whitespace() => words.push(std::mem::take(&mut word)),
            _ => word.push(c),
        }
    }
    words.push(word);
    words.retain(|word| !word.trim().is_empty());
    words
}

fn numbered(text: &str) -> HashMap<u8, Vec<String>> {
    let mut slots: HashMap<u8, Vec<String>> = HashMap::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let end = if rest.get(2..).is_some_and(|value| value.starts_with("((")) {
            rest.find("))").map_or(rest.len(), |at| at + 2)
        } else {
            rest.find(char::is_whitespace).unwrap_or(rest.len())
        };
        let (item, tail) = rest.split_at(end);
        rest = tail.trim_start();
        let slot = item.get(..2).and_then(|slot| slot.parse::<u8>().ok());
        let Some(slot) = slot else {
            continue;
        };
        let value = &item[2..];
        let values = slots.entry(slot).or_default();
        match value
            .strip_prefix("((")
            .and_then(|value| value.strip_suffix("))"))
        {
            Some(alternatives) => {
                let known = alternatives.split_whitespace().map(|word| match word {
                    "EOL" => END_OF_LINE.to_owned(),
                    word => word.to_owned(),
                });
                values.extend(known);
            }
            None if !value.is_empty() => values.push(value.to_owned()),
            None => {}
        }
    }
    slots
}

fn legacy_comments(text: &str) -> HashMap<u8, Vec<String>> {
    let mut slots: HashMap<u8, Vec<String>> = HashMap::new();
    for item in text.split_whitespace() {
        let slot = match item.as_bytes()[0] {
            b'0' => 0,
            b'1' => 3,
            b'2' => 4,
            _ => continue,
        };
        if item.len() > 1 {
            slots.entry(slot).or_default().push(item[1..].to_owned());
        }
    }
    slots
}

fn legacy_delimiters(text: &str) -> HashMap<u8, Vec<String>> {
    let marks: Vec<char> = text.trim().chars().collect();
    let mut slots = HashMap::new();
    for (mark, slot) in marks.iter().zip([0, 3, 6, 2, 5, 8]) {
        if *mark != '0' {
            slots.insert(slot, vec![mark.to_string()]);
        }
    }
    slots
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn slug(name: &str) -> String {
    let mut id = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_alphanumeric() {
            id.push(c);
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    id.trim_end_matches('-').to_owned()
}

fn add_region(
    language: &mut LanguageDef,
    open: &str,
    escape: &str,
    close: &[String],
    style: Style,
) {
    let ends_with_line = close.iter().any(|close| close == END_OF_LINE);
    let explicit = close.iter().find(|close| *close != END_OF_LINE);
    language.strings.push(StringDef {
        open: open.to_owned(),
        close: explicit.cloned().unwrap_or_default(),
        escape: escape.to_owned(),
        multiline: !ends_with_line && explicit.is_some(),
        style,
        ..StringDef::default()
    });
}

impl Imported {
    fn list(&self, name: &str) -> &str {
        self.lists.get(name).map_or("", |text| text.trim())
    }

    fn words(&self, names: &[&str]) -> Vec<String> {
        names
            .iter()
            .flat_map(|name| split_quoted(self.list(name)))
            .collect()
    }

    fn build(self) -> LanguageDef {
        let mut language = LanguageDef {
            id: slug(&self.name),
            name: self.name.clone(),
            extensions: self
                .extensions
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
            case_sensitive: !self.ignore_case,
            line_comment_position: match self.line_comment_position {
                0 => CommentPosition::Anywhere,
                _ => CommentPosition::LineStart,
            },
            operators: self.words(&["Operators1", "Operators2", "Operators"]),
            ..LanguageDef::default()
        };
        self.add_comments(&mut language);
        self.add_delimiters(&mut language);
        self.add_keywords(&mut language);
        self.add_folds(&mut language);
        let prefixes = self.words(&["Numbers, prefix1", "Numbers, prefix2", "Numbers, extras1"]);
        language.numbers.prefixes.extend(prefixes);
        language.numbers.prefixes.dedup();
        language
    }

    fn add_comments(&self, language: &mut LanguageDef) {
        let mut slots = numbered(self.list("Comments"));
        if slots.is_empty() {
            slots = legacy_comments(self.list("Comment"));
        }
        let mut take = |slot: u8| slots.remove(&slot).unwrap_or_default();
        let (line_open, line_escape, line_close) = (take(0), take(1), take(2));
        let ends = |close: &String| close == END_OF_LINE;
        if line_escape.is_empty() && line_close.iter().all(ends) {
            language.line_comments = line_open;
        } else {
            let escape = line_escape.first().map_or("", String::as_str);
            for open in &line_open {
                let mut close = line_close.clone();
                close.push(END_OF_LINE.to_owned());
                add_region(language, open, escape, &close, Style::Comment);
            }
        }
        let (open, close) = (take(3), take(4));
        for (index, open) in open.into_iter().enumerate() {
            if let Some(close) = close.get(index).or(close.first()) {
                language.block_comments.push(BlockComment {
                    open,
                    close: close.clone(),
                    ..BlockComment::default()
                });
            }
        }
    }

    fn add_delimiters(&self, language: &mut LanguageDef) {
        let text = self.list("Delimiters");
        let is_legacy = !self.lists.contains_key("Comments");
        let mut slots = if is_legacy {
            legacy_delimiters(text)
        } else {
            numbered(text)
        };
        for (index, style) in DELIMITER_STYLES.into_iter().enumerate() {
            let slot = index as u8 * 3;
            let mut take = |slot: u8| slots.remove(&slot).unwrap_or_default();
            let (open, escape, close) = (take(slot), take(slot + 1), take(slot + 2));
            let escape = escape.first().map_or("", String::as_str);
            let paired = open.len() == close.len();
            for (index, open) in open.iter().enumerate() {
                let close = if paired {
                    &close[index..=index]
                } else {
                    &close[..]
                };
                add_region(language, open, escape, close, style);
            }
        }
    }

    fn add_keywords(&self, language: &mut LanguageDef) {
        for (index, style) in KEYWORD_STYLES.into_iter().enumerate() {
            let number = index + 1;
            let words = self.words(&[&format!("Keywords{number}"), &format!("Words{number}")]);
            let is_plain = |word: &String| {
                !word.contains(char::is_whitespace)
                    && !word.starts_with(|c: char| c.is_ascii_digit())
                    && word.chars().all(is_word)
            };
            let (words, awkward): (Vec<_>, Vec<_>) = words.into_iter().partition(is_plain);
            for word in awkward {
                let head = if word.starts_with(char::is_alphanumeric) {
                    r"\b"
                } else {
                    ""
                };
                let closed = !self.prefixes[index] && word.ends_with(char::is_alphanumeric);
                let tail = match (self.prefixes[index], closed) {
                    (true, _) => r"\w*",
                    (false, true) => r"\b",
                    (false, false) => "",
                };
                language.rules.push(RuleDef {
                    pattern: format!("{head}{}{tail}", regex::escape(&word)),
                    style,
                    ..RuleDef::default()
                });
            }
            if !words.is_empty() {
                language.keywords.push(KeywordGroup {
                    style,
                    prefix: self.prefixes[index],
                    next: None,
                    words,
                });
            }
        }
    }

    fn add_folds(&self, language: &mut LanguageDef) {
        for group in ["Folders in code1", "Folders in code2"] {
            let words = |part: &str| self.words(&[&format!("{group}, {part}")]);
            let pair = FoldPair {
                open: words("open"),
                middle: words("middle"),
                close: words("close"),
            };
            if !pair.open.is_empty() && !pair.close.is_empty() {
                language.fold.pairs.push(pair);
            }
        }
        let (open, close) = (self.words(&["Folder+"]), self.words(&["Folder-"]));
        if !open.is_empty() && !close.is_empty() {
            language.fold.pairs.push(FoldPair {
                open,
                middle: Vec::new(),
                close,
            });
        }
        let in_comment = |part: &str| {
            let marks = self.words(&[&format!("Folders in comment, {part}")]);
            let comments = language.line_comments.iter();
            comments
                .flat_map(|comment| {
                    marks.iter().map(|mark| {
                        let boundary = if mark.starts_with(is_word) { r"\b" } else { "" };
                        let (comment, mark) = (regex::escape(comment), regex::escape(mark));
                        format!(r"^\s*{comment}.*{boundary}{mark}")
                    })
                })
                .collect::<Vec<_>>()
        };
        let (line_open, line_close) = (in_comment("open"), in_comment("close"));
        language.fold.line_open.extend(line_open);
        language.fold.line_close.extend(line_close);
    }
}
