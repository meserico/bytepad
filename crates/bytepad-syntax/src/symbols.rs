use serde::{Deserialize, Serialize};

use crate::{Language, LanguageDef};

const MAX_LINE: usize = 4096;
const TAB_WIDTH: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolKind {
    #[default]
    Function,
    Class,
    Heading,
    Section,
    Other,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Symbol {
    pub name: String,
    pub kind: SymbolKind,
    pub line: usize,
    pub parent: Option<String>,
}

fn indentation(line: &str) -> usize {
    line.bytes()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .map(|b| if b == b'\t' { TAB_WIDTH } else { 1 })
        .sum()
}

struct CommentSkipper<'a> {
    definition: &'a LanguageDef,
    close: Option<&'a str>,
}

impl CommentSkipper<'_> {
    fn is_comment(&mut self, line: &str) -> bool {
        let content = line.trim_start();
        if let Some(close) = self.close {
            if content.contains(close) {
                self.close = None;
            }
            return true;
        }
        let mut line_comments = self
            .definition
            .line_comments
            .iter()
            .chain(&self.definition.doc_comments);
        if line_comments.any(|open| content.starts_with(open.as_str())) {
            return true;
        }
        let opened = self
            .definition
            .block_comments
            .iter()
            .find(|comment| !comment.pattern && content.starts_with(comment.open.as_str()));
        let Some(comment) = opened else {
            return false;
        };
        if !content[comment.open.len()..].contains(comment.close.as_str()) {
            self.close = Some(&comment.close);
        }
        true
    }
}

pub(crate) fn collect(language: &Language, lines: &mut dyn Iterator<Item = &str>) -> Vec<Symbol> {
    let mut symbols = Vec::new();
    let Some(patterns) = language.symbol_patterns() else {
        return symbols;
    };
    let definition = language.definition();
    let mut comments = CommentSkipper {
        definition,
        close: None,
    };
    let mut parents: Vec<(usize, String)> = Vec::new();
    for (number, line) in lines.enumerate() {
        if line.len() > MAX_LINE || comments.is_comment(line) {
            continue;
        }
        let Some(found) = patterns.find(line, 0) else {
            continue;
        };
        let rule = &definition.symbols[found.which];
        let group = |index: usize| match index.checked_sub(1) {
            None => Some((found.start, found.end)),
            Some(index) => found.groups.get(index).copied().flatten(),
        };
        let Some((start, end)) = group(rule.group) else {
            continue;
        };
        let name = line[start..end].trim();
        if name.is_empty() || (rule.kind == SymbolKind::Function && language.is_keyword(name)) {
            continue;
        }
        let depth = match rule.level_group {
            Some(level) => group(level).map_or(0, |(start, end)| end - start),
            None => indentation(line),
        };
        while parents.last().is_some_and(|(parent, _)| *parent >= depth) {
            parents.pop();
        }
        symbols.push(Symbol {
            name: name.to_owned(),
            kind: rule.kind,
            line: number,
            parent: parents.last().map(|(_, name)| name.clone()),
        });
        if rule.kind != SymbolKind::Function && rule.kind != SymbolKind::Other {
            parents.push((depth, name.to_owned()));
        }
    }
    symbols
}
