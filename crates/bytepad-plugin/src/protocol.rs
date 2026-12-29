use serde::{Deserialize, Serialize};
use std::ops::Range;

pub const API_VERSION: u32 = 1;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct DocumentId(pub u64);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Startup,
    DocumentOpened,
    DocumentActivated,
    DocumentClosed,
    BeforeSave,
    DocumentSaved,
    LanguageChanged,
    TextChanged,
    SelectionChanged,
    CharacterTyped,
    ThemeChanged,
    TabPressed,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Startup {
        locale: String,
        dark: bool,
    },
    Command {
        id: String,
    },
    Panel {
        panel: String,
        widget: String,
        value: Value,
    },
    Dialog {
        dialog: String,
        values: Vec<(String, Value)>,
    },
    DocumentOpened {
        document: DocumentId,
    },
    DocumentActivated {
        document: DocumentId,
    },
    DocumentClosed {
        document: DocumentId,
    },
    BeforeSave {
        document: DocumentId,
        path: String,
    },
    DocumentSaved {
        document: DocumentId,
    },
    LanguageChanged {
        document: DocumentId,
    },
    TextChanged {
        document: DocumentId,
    },
    SelectionChanged {
        document: DocumentId,
    },
    CharacterTyped {
        character: char,
    },
    ThemeChanged {
        dark: bool,
    },
    TabPressed {
        back: bool,
    },
}

impl Event {
    pub fn kind(&self) -> Option<EventKind> {
        Some(match self {
            Self::Command { .. } | Self::Panel { .. } | Self::Dialog { .. } => return None,
            Self::Startup { .. } => EventKind::Startup,
            Self::DocumentOpened { .. } => EventKind::DocumentOpened,
            Self::DocumentActivated { .. } => EventKind::DocumentActivated,
            Self::DocumentClosed { .. } => EventKind::DocumentClosed,
            Self::BeforeSave { .. } => EventKind::BeforeSave,
            Self::DocumentSaved { .. } => EventKind::DocumentSaved,
            Self::LanguageChanged { .. } => EventKind::LanguageChanged,
            Self::TextChanged { .. } => EventKind::TextChanged,
            Self::SelectionChanged { .. } => EventKind::SelectionChanged,
            Self::CharacterTyped { .. } => EventKind::CharacterTyped,
            Self::ThemeChanged { .. } => EventKind::ThemeChanged,
            Self::TabPressed { .. } => EventKind::TabPressed,
        })
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Value {
    #[default]
    Clicked,
    Text(String),
    Checked(bool),
    Selected(usize),
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Widget {
    Row(Vec<Widget>),
    Code(String),
    TextArea {
        id: String,
        label: String,
        value: String,
    },
    Choice {
        id: String,
        label: String,
        options: Vec<String>,
        selected: usize,
    },
    Tree {
        id: String,
        nodes: Vec<TreeNode>,
    },
    Table {
        id: String,
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Heading(String),
    Label(String),
    Separator,
    Button {
        id: String,
        label: String,
    },
    Input {
        id: String,
        label: String,
        value: String,
    },
    Checkbox {
        id: String,
        label: String,
        value: bool,
    },
    List {
        id: String,
        items: Vec<String>,
        selected: Option<usize>,
    },
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct TreeNode {
    pub depth: usize,
    pub label: String,
    pub detail: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineTone {
    Added,
    Removed,
    Changed,
    Info,
    Warning,
    Error,
    Muted,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Decorations {
    pub lines: Vec<(usize, LineTone)>,
    pub spans: Vec<(Range<usize>, LineTone)>,
    pub colors: Vec<(Range<usize>, [u8; 3])>,
    pub gaps: Vec<(usize, usize)>,
    pub lead: usize,
    pub aligned: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Indent {
    pub width: usize,
    pub use_spaces: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Time {
    pub seconds: i64,
    pub millis: u32,
    pub offset: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Selection {
    pub anchor: usize,
    pub caret: usize,
}

impl Selection {
    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.caret
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct DocumentInfo {
    pub id: DocumentId,
    pub title: String,
    pub path: Option<String>,
    pub language: String,
    pub encoding: String,
    pub line_ending: String,
    pub indent: Indent,
    pub modified: bool,
    pub read_only: bool,
    pub length: usize,
    pub lines: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    #[default]
    Info,
    Success,
    Error,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    Active,
    Documents,
    Info(DocumentId),
    Activate(DocumentId),
    NewDocument {
        text: String,
        language: String,
    },
    SetLanguage {
        document: DocumentId,
        language: String,
    },
    Text {
        document: DocumentId,
        range: Option<Range<usize>>,
    },
    Lines {
        document: DocumentId,
        range: Range<usize>,
    },
    LineAt {
        document: DocumentId,
        position: usize,
    },
    LineStart {
        document: DocumentId,
        line: usize,
    },
    Edit {
        document: DocumentId,
        edits: Vec<Edit>,
    },
    Selections(DocumentId),
    SetSelections {
        document: DocumentId,
        selections: Vec<Selection>,
    },
    Mark {
        document: DocumentId,
        style: u8,
        ranges: Vec<Range<usize>>,
    },
    ClearMarks {
        document: DocumentId,
        style: u8,
    },
    Bookmarks(DocumentId),
    SetBookmarks {
        document: DocumentId,
        lines: Vec<usize>,
    },
    Notify {
        text: String,
        tone: Tone,
    },
    SetStatus(String),
    ShowPanel {
        panel: String,
        title: String,
        widgets: Vec<Widget>,
    },
    HidePanel(String),
    ShowDialog {
        dialog: String,
        title: String,
        confirm: String,
        widgets: Vec<Widget>,
    },
    Decorate {
        document: DocumentId,
        decorations: Decorations,
    },
    SideBySide {
        left: DocumentId,
        right: DocumentId,
    },
    SetIndent {
        document: DocumentId,
        indent: Indent,
    },
    SetFormat {
        document: DocumentId,
        encoding: Option<String>,
        line_ending: Option<String>,
    },
    Translate(String),
    Consume,
    Random(usize),
    Now,
    RunAction(String),
    LoadData(String),
    StoreData {
        key: String,
        value: Option<String>,
    },
    ReadClipboard,
    WriteClipboard(String),
    ReadFile(String),
    WriteFile {
        path: String,
        text: String,
    },
    ListFolder(String),
    OpenFile(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    Files,
    Clipboard,
}

impl Request {
    pub fn permission(&self) -> Option<Permission> {
        match self {
            Self::ReadClipboard | Self::WriteClipboard(_) => Some(Permission::Clipboard),
            Self::ReadFile(_) | Self::WriteFile { .. } | Self::ListFolder(_) | Self::OpenFile(_) => {
                Some(Permission::Files)
            }
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Response {
    Done,
    Document(Option<DocumentId>),
    Documents(Vec<DocumentInfo>),
    Info(DocumentInfo),
    Text(Option<String>),
    Names(Vec<String>),
    Number(usize),
    Numbers(Vec<usize>),
    Selections(Vec<Selection>),
    Bytes(Vec<u8>),
    Time(Time),
    Failed(String),
}
