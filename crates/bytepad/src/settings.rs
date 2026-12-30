use crate::{command::Command, shortcut::Shortcut, ui::theme::StyleOverrides};
use bytepad_core::{
    edit::{Deletion, Indent, Motion},
    search::Query,
    text::Eol,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Completion {
    Off,
    Functions,
    Words,
    Both,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaretStyle {
    Line,
    Block,
    Underline,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileWatch {
    Off,
    Ask,
    Reload,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Panel {
    Workspace,
    Project,
    DocumentList,
    FunctionList,
    Clipboard,
    Characters,
    Plugins,
}

impl Panel {
    pub const ALL: [Self; 7] = [
        Self::Workspace,
        Self::Project,
        Self::DocumentList,
        Self::FunctionList,
        Self::Clipboard,
        Self::Characters,
        Self::Plugins,
    ];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub locale: Option<String>,
    pub theme: String,
    pub light_theme: String,
    pub dark_theme: String,
    pub styles: BTreeMap<String, StyleOverrides>,
    pub ui_scale: f32,
    pub font: Option<String>,
    pub font_size: f32,
    pub line_height: f32,
    pub zoom: i32,
    pub show_toolbar: bool,
    pub show_status_bar: bool,
    pub show_line_numbers: bool,
    pub show_bookmarks: bool,
    pub show_folding: bool,
    pub show_changes: bool,
    pub show_spaces: bool,
    pub show_eol: bool,
    pub show_control: bool,
    pub show_guides: bool,
    pub show_wrap_symbol: bool,
    pub highlight_current_line: bool,
    pub highlight_occurrences: bool,
    pub occurrences_match_case: bool,
    pub occurrences_whole_word: bool,
    pub clickable_links: bool,
    pub word_wrap: bool,
    pub scroll_past_end: bool,
    pub edge_column: usize,
    pub caret: CaretStyle,
    pub caret_width: f32,
    pub caret_blink: bool,
    pub indent: Indent,
    pub indent_overrides: BTreeMap<String, Indent>,
    pub auto_indent: bool,
    pub auto_close: bool,
    pub word_chars: String,
    pub completion: Completion,
    pub completion_min_chars: usize,
    pub completion_ignore_numbers: bool,
    pub parameter_hints: bool,
    pub new_eol: Eol,
    pub new_encoding: String,
    pub new_language: String,
    pub detect_encoding: bool,
    pub extensions: BTreeMap<String, String>,
    pub restore_session: bool,
    pub snapshot: bool,
    pub snapshot_seconds: u64,
    pub backup: bool,
    pub watch: FileWatch,
    pub single_window: bool,
    pub recent_limit: usize,
    pub large_file_mb: u64,
    pub search_url: String,
    pub date_format: String,
    pub confirm_save_all: bool,
    pub confirm_replace_all: bool,
    pub panel: Option<Panel>,
    pub panel_width: f32,
    pub document_map: bool,
    pub split_vertical: bool,
    pub split_ratio: f32,
    pub sync_vertical: bool,
    pub sync_horizontal: bool,
    pub always_on_top: bool,
    pub shortcuts: BTreeMap<String, Option<Shortcut>>,
    pub plugins_enabled: bool,
    pub disabled_plugins: BTreeSet<String>,
    pub enabled_plugins: BTreeSet<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            locale: None,
            theme: "graphite".into(),
            light_theme: "paper".into(),
            dark_theme: "graphite".into(),
            styles: BTreeMap::new(),
            ui_scale: 1.0,
            font: None,
            font_size: 14.0,
            line_height: 1.45,
            zoom: 0,
            show_toolbar: true,
            show_status_bar: true,
            show_line_numbers: true,
            show_bookmarks: true,
            show_folding: true,
            show_changes: true,
            show_spaces: false,
            show_eol: false,
            show_control: true,
            show_guides: true,
            show_wrap_symbol: false,
            highlight_current_line: true,
            highlight_occurrences: true,
            occurrences_match_case: false,
            occurrences_whole_word: true,
            clickable_links: true,
            word_wrap: false,
            scroll_past_end: false,
            edge_column: 0,
            caret: CaretStyle::Line,
            caret_width: 2.0,
            caret_blink: true,
            indent: Indent::default(),
            indent_overrides: [("makefile", 8), ("go", 4)]
                .map(|(id, width)| {
                    (
                        id.to_owned(),
                        Indent {
                            width,
                            use_spaces: false,
                        },
                    )
                })
                .into(),
            auto_indent: true,
            auto_close: true,
            word_chars: String::new(),
            completion: Completion::Both,
            completion_min_chars: 2,
            completion_ignore_numbers: true,
            parameter_hints: true,
            new_eol: Eol::native(),
            new_encoding: "utf-8".into(),
            new_language: String::new(),
            detect_encoding: true,
            extensions: BTreeMap::new(),
            restore_session: true,
            snapshot: true,
            snapshot_seconds: 7,
            backup: false,
            watch: FileWatch::Ask,
            single_window: true,
            recent_limit: 15,
            large_file_mb: 200,
            search_url: "https://duckduckgo.com/?q={query}".into(),
            date_format: "%Y-%m-%d %H:%M:%S".into(),
            confirm_save_all: false,
            confirm_replace_all: true,
            panel: None,
            panel_width: 260.0,
            document_map: false,
            split_vertical: false,
            split_ratio: 0.5,
            sync_vertical: false,
            sync_horizontal: false,
            always_on_top: false,
            shortcuts: BTreeMap::new(),
            plugins_enabled: true,
            disabled_plugins: BTreeSet::new(),
            enabled_plugins: BTreeSet::new(),
        }
    }
}

impl Settings {
    pub fn zoom(&self) -> f32 {
        self.ui_scale.clamp(0.6, 2.5)
    }

    pub fn indent_for(&self, language: &str) -> Indent {
        let mut indent = *self.indent_overrides.get(language).unwrap_or(&self.indent);
        indent.width = indent.width.clamp(1, 32);
        indent
    }

    pub fn editor_font_size(&self) -> f32 {
        (self.font_size + self.zoom as f32).clamp(5.0, 96.0)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Command(Command),
    Type(String),
    Paste(String),
    NewLine,
    Tab { back: bool },
    Move { motion: Motion, extend: bool },
    Delete(DeleteStep),
    Find { query: Query, forward: bool },
    ReplaceAll { query: Query, with: String },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeleteStep {
    Backward,
    Forward,
    WordBackward,
    WordForward,
    ToLineStart,
    ToLineEnd,
}

impl From<DeleteStep> for Deletion {
    fn from(step: DeleteStep) -> Self {
        match step {
            DeleteStep::Backward => Self::Backward,
            DeleteStep::Forward => Self::Forward,
            DeleteStep::WordBackward => Self::WordBackward,
            DeleteStep::WordForward => Self::WordForward,
            DeleteStep::ToLineStart => Self::ToLineStart,
            DeleteStep::ToLineEnd => Self::ToLineEnd,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedMacro {
    pub steps: Vec<Step>,
    pub shortcut: Option<Shortcut>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedRun {
    pub command: String,
    pub shortcut: Option<Shortcut>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Automation {
    pub macros: BTreeMap<String, SavedMacro>,
    pub runs: BTreeMap<String, SavedRun>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionFile {
    pub path: Option<PathBuf>,
    pub title: String,
    pub snapshot: Option<PathBuf>,
    pub language: String,
    pub encoding: String,
    pub eol: Eol,
    pub carets: [(usize, usize); 2],
    pub scroll: [f64; 2],
    pub bookmarks: Vec<usize>,
    pub folds: Vec<usize>,
    pub color: Option<u8>,
    pub pinned: bool,
    pub read_only: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub files: Vec<SessionFile>,
    pub panes: [Vec<usize>; 2],
    pub active: [usize; 2],
    pub second_focused: bool,
    pub folders: Vec<PathBuf>,
    pub recent: Vec<PathBuf>,
    pub projects: Vec<ProjectNode>,
    pub find_history: Vec<String>,
    pub replace_history: Vec<String>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectNode {
    Group { name: String, children: Vec<ProjectNode> },
    File(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub config: PathBuf,
    pub data: PathBuf,
}

impl Paths {
    pub fn discover(portable: Option<PathBuf>) -> Self {
        if let Some(root) = portable {
            return Self {
                config: root.clone(),
                data: root,
            };
        }
        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let variable = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let (config, data) = if cfg!(windows) {
            let roaming = variable("APPDATA").unwrap_or_else(|| home.join("AppData/Roaming"));
            (roaming.clone(), roaming)
        } else if cfg!(target_os = "macos") {
            let support = home.join("Library/Application Support");
            (support.clone(), support)
        } else {
            (
                variable("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")),
                variable("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share")),
            )
        };
        let name = if cfg!(target_os = "linux") {
            "bytepad"
        } else {
            "BytePad"
        };
        Self {
            config: config.join(name),
            data: data.join(name),
        }
    }

    pub fn settings(&self) -> PathBuf {
        self.config.join("settings.json")
    }

    pub fn automation(&self) -> PathBuf {
        self.config.join("macros.json")
    }

    pub fn session(&self) -> PathBuf {
        self.data.join("session.json")
    }

    pub fn window(&self) -> PathBuf {
        self.data.join("window.ron")
    }

    pub fn snapshots(&self) -> PathBuf {
        self.data.join("snapshots")
    }

    pub fn languages(&self) -> PathBuf {
        self.config.join("languages")
    }

    pub fn plugins(&self) -> PathBuf {
        self.data.join("plugins")
    }

    pub fn bundled_plugins() -> Option<PathBuf> {
        let folder = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.to_owned()));
        let beside = |tail: &str| folder.as_ref().map(|f| f.join(tail));
        let places = [
            std::env::var_os("BYTEPAD_PLUGINS").map(PathBuf::from),
            beside("plugins"),
            beside("../share/bytepad/plugins"),
            beside("../Resources/plugins"),
        ];
        places.into_iter().flatten().find(|path| path.join("locales").is_dir())
    }

    pub fn plugin_config(&self) -> PathBuf {
        self.config.join("plugins")
    }
}

pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(bytes) = std::fs::read(path) else {
        return T::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        let _ = std::fs::rename(path, path.with_extension("json.invalid"));
        T::default()
    })
}

pub fn store<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    bytepad_core::file::write_atomic(path, &serde_json::to_vec_pretty(value)?)
}
