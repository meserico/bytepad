use crate::languages::Language;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ViewId {
    #[default]
    Main,
    Second,
}

impl ViewId {
    pub const ALL: [ViewId; 2] = [ViewId::Main, ViewId::Second];

    pub fn index(self) -> usize {
        match self {
            ViewId::Main => 0,
            ViewId::Second => 1,
        }
    }

    pub fn from_index(index: i64) -> Option<Self> {
        match index {
            0 => Some(ViewId::Main),
            1 => Some(ViewId::Second),
            _ => None,
        }
    }

    pub fn other(self) -> Self {
        match self {
            ViewId::Main => ViewId::Second,
            ViewId::Second => ViewId::Main,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BufferId(pub u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CommandId(pub i32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Eol {
    CrLf,
    Cr,
    #[default]
    Lf,
}

impl Eol {
    pub fn code(self) -> i64 {
        match self {
            Eol::CrLf => 0,
            Eol::Cr => 1,
            Eol::Lf => 2,
        }
    }

    pub fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(Eol::CrLf),
            1 => Some(Eol::Cr),
            2 => Some(Eol::Lf),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Eol::CrLf => "\r\n",
            Eol::Cr => "\r",
            Eol::Lf => "\n",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Encoding {
    Legacy,
    Utf8Bom,
    Utf16BeBom,
    Utf16LeBom,
    #[default]
    Utf8,
    Ascii,
    Utf16Be,
    Utf16Le,
}

impl Encoding {
    const ALL: [Encoding; 8] = [
        Encoding::Legacy,
        Encoding::Utf8Bom,
        Encoding::Utf16BeBom,
        Encoding::Utf16LeBom,
        Encoding::Utf8,
        Encoding::Ascii,
        Encoding::Utf16Be,
        Encoding::Utf16Le,
    ];

    pub fn code(self) -> i64 {
        self as i64
    }

    pub fn from_code(code: i64) -> Option<Self> {
        usize::try_from(code)
            .ok()
            .and_then(|index| Self::ALL.get(index).copied())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatusField {
    DocumentType,
    DocumentSize,
    CursorPosition,
    EolFormat,
    Encoding,
    TypingMode,
}

impl StatusField {
    pub fn from_code(code: i64) -> Option<Self> {
        Some(match code {
            0 => StatusField::DocumentType,
            1 => StatusField::DocumentSize,
            2 => StatusField::CursorPosition,
            3 => StatusField::EolFormat,
            4 => StatusField::Encoding,
            5 => StatusField::TypingMode,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BufferInfo {
    pub path: String,
    pub language: Language,
    pub encoding: Encoding,
    pub eol: Eol,
    pub dirty: bool,
    pub read_only: bool,
    pub untitled: bool,
}
