mod definition;
mod error;
mod frame;
mod import;
mod language;
mod lexer;
mod markup;
mod pattern;
mod registry;
mod style;
mod symbols;

pub use definition::{
    AutoClose, BlockComment, CommentPosition, EmbeddedDef, FoldDef, FoldPair, InterpolationDef, KeywordGroup,
    LanguageDef, NumberDef, RuleDef, SectionDef, StringDef, SymbolDef,
};
pub use error::SyntaxError;
pub use import::import_udl_xml;
pub use language::Language;
pub use lexer::{Lexer, LineResult, StateId};
pub use registry::{LanguageInfo, LanguageRegistry};
pub use style::{Span, Style};
pub use symbols::{Symbol, SymbolKind};
