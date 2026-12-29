use serde::{Deserialize, Serialize};

macro_rules! styles {
    ($($variant:ident $key:literal,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        #[repr(u8)]
        pub enum Style {
            #[default]
            $($variant,)*
        }

        impl Style {
            pub const ALL: &[Style] = &[$(Style::$variant,)*];

            pub fn key(self) -> &'static str {
                match self {
                    $(Style::$variant => $key,)*
                }
            }
        }
    };
}

styles! {
    Default "default",
    Comment "comment",
    DocComment "doc_comment",
    Keyword "keyword",
    Keyword2 "keyword2",
    Type "type",
    Builtin "builtin",
    String "string",
    Character "character",
    Escape "escape",
    Number "number",
    Operator "operator",
    Preprocessor "preprocessor",
    Function "function",
    Variable "variable",
    Constant "constant",
    Tag "tag",
    Attribute "attribute",
    Entity "entity",
    Heading "heading",
    Emphasis "emphasis",
    Strong "strong",
    Link "link",
    Inserted "inserted",
    Deleted "deleted",
    Changed "changed",
    Label "label",
    Regex "regex",
    Error "error",
    User1 "user1",
    User2 "user2",
    User3 "user3",
    User4 "user4",
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub start: u32,
    pub end: u32,
    pub style: Style,
}
