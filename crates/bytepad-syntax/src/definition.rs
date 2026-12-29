use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::{Style, SymbolKind, SyntaxError};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentPosition {
    #[default]
    Anywhere,
    AfterSpace,
    LineStart,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BlockComment {
    pub open: String,
    pub close: String,
    pub pattern: bool,
    pub nested: bool,
    pub line_start: bool,
    pub style: Style,
}

impl Default for BlockComment {
    fn default() -> Self {
        Self {
            open: String::new(),
            close: String::new(),
            pattern: false,
            nested: false,
            line_start: false,
            style: Style::Comment,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StringDef {
    pub open: String,
    pub close: String,
    pub pattern: bool,
    pub escape: String,
    pub doubled: bool,
    pub multiline: bool,
    pub nested: bool,
    pub heredoc: bool,
    pub style: Style,
    pub interpolation: Vec<InterpolationDef>,
    pub inner: Vec<RuleDef>,
}

impl Default for StringDef {
    fn default() -> Self {
        Self {
            open: String::new(),
            close: String::new(),
            pattern: false,
            escape: String::new(),
            doubled: false,
            multiline: false,
            nested: false,
            heredoc: false,
            style: Style::String,
            interpolation: Vec::new(),
            inner: Vec::new(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InterpolationDef {
    pub open: String,
    pub close: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KeywordGroup {
    pub style: Style,
    pub prefix: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<Style>,
    #[serde(with = "word_list")]
    pub words: Vec<String>,
}

impl Default for KeywordGroup {
    fn default() -> Self {
        Self {
            style: Style::Keyword,
            prefix: false,
            next: None,
            words: Vec::new(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NumberDef {
    pub enabled: bool,
    pub leading_dot: bool,
    pub separators: String,
    #[serde(with = "word_list")]
    pub prefixes: Vec<String>,
}

impl Default for NumberDef {
    fn default() -> Self {
        Self {
            enabled: true,
            leading_dot: true,
            separators: "_".into(),
            prefixes: ["0x", "0b", "0o"].map(String::from).to_vec(),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RuleDef {
    pub pattern: String,
    pub style: Style,
    pub styles: Vec<Style>,
    pub lookahead: bool,
    pub expression_start: bool,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EmbeddedDef {
    pub open: String,
    pub close: String,
    pub tag: String,
    pub language: String,
    pub anywhere: bool,
    pub balanced: bool,
    pub fold: bool,
    pub style: Style,
    pub body_style: Style,
}

impl Default for EmbeddedDef {
    fn default() -> Self {
        Self {
            open: String::new(),
            close: String::new(),
            tag: String::new(),
            language: String::new(),
            anywhere: false,
            balanced: false,
            fold: false,
            style: Style::Preprocessor,
            body_style: Style::Default,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FoldPair {
    #[serde(with = "word_list")]
    pub open: Vec<String>,
    #[serde(with = "word_list")]
    pub middle: Vec<String>,
    #[serde(with = "word_list")]
    pub close: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SectionDef {
    pub pattern: String,
    pub level: u32,
    pub level_from_match: bool,
}

impl Default for SectionDef {
    fn default() -> Self {
        Self {
            pattern: String::new(),
            level: 1,
            level_from_match: false,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FoldDef {
    pub indentation: bool,
    pub comments: bool,
    pub line_open: Vec<String>,
    pub line_close: Vec<String>,
    pub pairs: Vec<FoldPair>,
    pub sections: Vec<SectionDef>,
}

impl Default for FoldDef {
    fn default() -> Self {
        Self {
            indentation: false,
            comments: true,
            line_open: Vec::new(),
            line_close: Vec::new(),
            pairs: Vec::new(),
            sections: Vec::new(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AutoClose {
    pub open: String,
    pub close: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SymbolDef {
    pub pattern: String,
    pub kind: SymbolKind,
    pub group: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level_group: Option<usize>,
}

impl Default for SymbolDef {
    fn default() -> Self {
        Self {
            pattern: String::new(),
            kind: SymbolKind::Function,
            group: 1,
            level_group: None,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LanguageDef {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    #[serde(with = "word_list")]
    pub replace: Vec<String>,
    #[serde(with = "word_list")]
    pub extensions: Vec<String>,
    #[serde(with = "word_list")]
    pub filenames: Vec<String>,
    pub first_line: Vec<String>,
    pub hints: Vec<String>,
    pub priority: i32,
    pub case_sensitive: bool,
    pub markup: bool,
    #[serde(with = "word_list")]
    pub void_tags: Vec<String>,
    pub word_chars: String,
    pub word_starts: String,
    pub member_access: String,
    pub calls: bool,
    pub case_styles: bool,
    #[serde(with = "word_list")]
    pub line_comments: Vec<String>,
    #[serde(with = "word_list")]
    pub doc_comments: Vec<String>,
    pub line_comment_position: CommentPosition,
    #[serde(with = "word_list")]
    pub operators: Vec<String>,
    pub numbers: NumberDef,
    pub fold: FoldDef,
    pub block_comments: Vec<BlockComment>,
    pub strings: Vec<StringDef>,
    pub keywords: Vec<KeywordGroup>,
    pub rules: Vec<RuleDef>,
    pub embedded: Vec<EmbeddedDef>,
    pub auto_close: Vec<AutoClose>,
    pub symbols: Vec<SymbolDef>,
    pub signatures: BTreeMap<String, Vec<String>>,
}

impl Default for LanguageDef {
    fn default() -> Self {
        let pair = |open: &str, close: &str| AutoClose {
            open: open.into(),
            close: close.into(),
        };
        Self {
            id: String::new(),
            name: String::new(),
            extends: None,
            replace: Vec::new(),
            extensions: Vec::new(),
            filenames: Vec::new(),
            first_line: Vec::new(),
            hints: Vec::new(),
            priority: 0,
            case_sensitive: true,
            markup: false,
            void_tags: Vec::new(),
            word_chars: String::new(),
            word_starts: String::new(),
            member_access: String::new(),
            calls: false,
            case_styles: false,
            line_comments: Vec::new(),
            doc_comments: Vec::new(),
            line_comment_position: CommentPosition::Anywhere,
            operators: Vec::new(),
            numbers: NumberDef::default(),
            fold: FoldDef::default(),
            block_comments: Vec::new(),
            strings: Vec::new(),
            keywords: Vec::new(),
            rules: Vec::new(),
            embedded: Vec::new(),
            auto_close: vec![
                pair("(", ")"),
                pair("[", "]"),
                pair("{", "}"),
                pair("\"", "\""),
            ],
            symbols: Vec::new(),
            signatures: BTreeMap::new(),
        }
    }
}

impl LanguageDef {
    pub fn from_toml(source: &str) -> Result<Self, SyntaxError> {
        Ok(toml::from_str(source)?)
    }

    pub fn to_toml(&self) -> Result<String, SyntaxError> {
        Ok(toml::to_string_pretty(&self.to_table()?)?)
    }

    pub(crate) fn to_table(&self) -> Result<Table, SyntaxError> {
        let mut table = Table::try_from(self)?;
        strip_defaults(&mut table, &Table::try_from(Self::default())?);
        Ok(table)
    }
}

fn strip_defaults(table: &mut Table, defaults: &Table) {
    table.retain(|key, value| {
        let Some(default) = defaults.get(key) else {
            return true;
        };
        if let (Value::Table(inner), Value::Table(default)) = (&mut *value, default) {
            strip_defaults(inner, default);
            return !inner.is_empty();
        }
        value != default
    });
}

const IDENTITY: [&str; 8] = [
    "id",
    "name",
    "extends",
    "replace",
    "extensions",
    "filenames",
    "first_line",
    "hints",
];
const ACCUMULATED: [&str; 5] = ["keywords", "rules", "embedded", "symbols", "signatures"];

pub(crate) fn word_values(table: &Table, key: &str) -> Vec<String> {
    match table.get(key) {
        Some(Value::String(words)) => words.split_whitespace().map(str::to_owned).collect(),
        Some(Value::Array(words)) => words
            .iter()
            .filter_map(|word| word.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn inherit(child: &mut Table, parent: Table) {
    let replaced = word_values(child, "replace");
    for (key, inherited) in parent {
        if IDENTITY.contains(&key.as_str()) || key == "priority" || replaced.contains(&key) {
            continue;
        }
        match (child.get_mut(&key), inherited) {
            (None, inherited) => {
                child.insert(key, inherited);
            }
            (Some(Value::Array(own)), Value::Array(inherited))
                if ACCUMULATED.contains(&key.as_str()) =>
            {
                own.extend(inherited);
            }
            (Some(Value::Table(own)), Value::Table(inherited)) => {
                for (key, value) in inherited {
                    own.entry(key).or_insert(value);
                }
            }
            _ => {}
        }
    }
    child.remove("extends");
    child.remove("replace");
}

mod word_list {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Words {
        Line(String),
        List(Vec<String>),
    }

    pub fn serialize<S: Serializer>(words: &[String], serializer: S) -> Result<S::Ok, S::Error> {
        let plain = |word: &String| !word.is_empty() && !word.contains(char::is_whitespace);
        if words.iter().all(plain) {
            serializer.serialize_str(&words.join(" "))
        } else {
            words.serialize(serializer)
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<String>, D::Error> {
        Ok(match Words::deserialize(deserializer)? {
            Words::Line(line) => line.split_whitespace().map(str::to_owned).collect(),
            Words::List(list) => list,
        })
    }
}
