use thiserror::Error;

#[derive(Debug, Error)]
pub enum SyntaxError {
    #[error("cannot read the file: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid definition: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("cannot write the definition: {0}")]
    Write(#[from] toml::ser::Error),
    #[error("invalid XML: {0}")]
    Xml(String),
    #[error("invalid pattern `{pattern}`: {reason}")]
    Pattern { pattern: String, reason: String },
    #[error("unknown parent language `{0}`")]
    UnknownParent(String),
    #[error("languages extend each other in a loop: `{0}`")]
    ParentLoop(String),
    #[error("the definition has no id")]
    MissingId,
    #[error("the file contains no language")]
    NoLanguage,
}
