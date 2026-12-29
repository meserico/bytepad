use bytepad_plugin::{API_VERSION, EventKind, Permission};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

pub const FILE_NAME: &str = "plugin.toml";

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("{0}")]
    Read(#[from] std::io::Error),
    #[error("{0}")]
    Syntax(#[from] toml::de::Error),
    #[error("invalid identifier: {0}")]
    Identifier(String),
    #[error("plugin API {found} is not supported (supported: {API_VERSION})")]
    Version { found: u32 },
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandDef {
    pub id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    titles: BTreeMap<String, String>,
    #[serde(default)]
    pub shortcut: Option<String>,
}

impl CommandDef {
    pub fn title(&self, locale: &str) -> &str {
        let language = locale.split('-').next().unwrap_or(locale);
        self.titles
            .get(locale)
            .or_else(|| self.titles.get(language))
            .unwrap_or(&self.title)
    }
}

fn default_module() -> String {
    "plugin.wasm".into()
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub version: String,
    pub api: u32,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default = "default_module")]
    pub module: String,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    #[serde(default)]
    pub events: Vec<EventKind>,
    #[serde(default)]
    pub commands: Vec<CommandDef>,
}

pub fn is_identifier(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && !text.starts_with('-')
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Manifest {
    pub fn parse(source: &str) -> Result<Self, ManifestError> {
        let manifest: Self = toml::from_str(source)?;
        if manifest.api != API_VERSION {
            return Err(ManifestError::Version { found: manifest.api });
        }
        let commands = manifest.commands.iter().map(|c| c.id.as_str());
        if let Some(bad) = commands.chain([manifest.id.as_str()]).find(|id| !is_identifier(id)) {
            return Err(ManifestError::Identifier(bad.to_owned()));
        }
        let module = manifest.module.strip_suffix(".wasm").unwrap_or_default();
        if !is_identifier(&module.replace('_', "-")) {
            return Err(ManifestError::Identifier(manifest.module));
        }
        Ok(manifest)
    }

    pub fn load(folder: &Path) -> Result<Self, ManifestError> {
        Self::parse(&std::fs::read_to_string(folder.join(FILE_NAME))?)
    }
}
