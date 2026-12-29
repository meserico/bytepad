use crate::types::{BufferId, ViewId};
use crate::{host_messages as msg, sci};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NotificationTicket(pub u32);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorNotification {
    Ready,
    FileBeforeLoad,
    FileLoadFailed(BufferId),
    FileBeforeOpen(BufferId),
    FileOpened(BufferId),
    FileBeforeClose(BufferId),
    FileClosed(BufferId),
    FileBeforeSave(BufferId),
    FileSaved(BufferId),
    FileBeforeRename(BufferId),
    FileRenameCancelled(BufferId),
    FileRenamed(BufferId),
    FileBeforeDelete(BufferId),
    FileDeleteFailed(BufferId),
    FileDeleted(BufferId),
    SnapshotLoaded(BufferId),
    BufferActivated(BufferId),
    LanguageChanged(BufferId),
    ReadOnlyChanged {
        buffer: BufferId,
        read_only: bool,
        dirty: bool,
    },
    DocumentOrderChanged {
        buffer: BufferId,
        index: usize,
    },
    GloballyModified(BufferId),
    StylesUpdated(BufferId),
    DarkModeChanged(bool),
    UiLanguageChanged,
    CommandLine(String),
    BeforeShutdown,
    ShutdownCancelled,
    Shutdown,
    Modified {
        view: ViewId,
        position: usize,
        inserted: String,
        deleted: String,
        line: usize,
        origin: ModificationOrigin,
    },
    UpdateUi {
        view: ViewId,
        changes: UiChanges,
    },
    SelectionChanged(ViewId),
    CharAdded {
        view: ViewId,
        character: char,
    },
    SavePointReached(ViewId),
    SavePointLeft(ViewId),
    ReadOnlyEditAttempt(ViewId),
    DoubleClick {
        view: ViewId,
        position: usize,
        line: usize,
        modifiers: Modifiers,
    },
    MarginClick {
        view: ViewId,
        position: usize,
        margin: usize,
        modifiers: Modifiers,
    },
    IndicatorClick {
        view: ViewId,
        position: usize,
        modifiers: Modifiers,
    },
    CallTipClick {
        view: ViewId,
        position: usize,
    },
    CompletionSelected {
        view: ViewId,
        position: usize,
        text: String,
    },
    CompletionCancelled(ViewId),
    UserListSelected {
        view: ViewId,
        list: i32,
        position: usize,
        text: String,
    },
    Zoom(ViewId),
    FocusGained(ViewId),
    FocusLost(ViewId),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModificationOrigin {
    #[default]
    User,
    Undo,
    Redo,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiChanges {
    pub content: bool,
    pub selection: bool,
    pub vertical_scroll: bool,
    pub horizontal_scroll: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NotificationSource {
    #[default]
    Host,
    Main,
    Second,
    Buffer,
}

impl From<ViewId> for NotificationSource {
    fn from(view: ViewId) -> Self {
        match view {
            ViewId::Main => NotificationSource::Main,
            ViewId::Second => NotificationSource::Second,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NativeNotification {
    pub source: NotificationSource,
    pub code: u32,
    pub id: u64,
    pub origin: u64,
    pub position: i64,
    pub length: i64,
    pub lines_added: i64,
    pub line: i64,
    pub ch: i32,
    pub modifiers: i32,
    pub modification: i32,
    pub updated: i32,
    pub list_type: i32,
    pub margin: i32,
    pub text: Option<Vec<u8>>,
}

impl NativeNotification {
    pub(crate) fn fields(&self) -> [i64; 10] {
        [
            self.position,
            self.length,
            self.lines_added,
            self.line,
            self.ch.into(),
            self.modifiers.into(),
            self.modification.into(),
            self.updated.into(),
            self.list_type.into(),
            self.margin.into(),
        ]
    }

    fn host(code: u32, id: u64) -> Self {
        Self {
            code,
            id,
            ..Self::default()
        }
    }

    fn from_buffer(code: u32, buffer: BufferId, id: u64) -> Self {
        Self {
            source: NotificationSource::Buffer,
            code,
            id,
            origin: buffer.0,
            ..Self::default()
        }
    }

    fn view(view: ViewId, code: u32) -> Self {
        Self {
            source: view.into(),
            code,
            ..Self::default()
        }
    }
}

impl Modifiers {
    fn bits(self) -> i32 {
        i32::from(self.shift) | i32::from(self.ctrl) << 1 | i32::from(self.alt) << 2
    }
}

impl UiChanges {
    fn bits(self) -> i32 {
        i32::from(self.content)
            | i32::from(self.selection) << 1
            | i32::from(self.vertical_scroll) << 2
            | i32::from(self.horizontal_scroll) << 3
    }
}

pub fn line_breaks(text: &str) -> usize {
    let bytes = text.as_bytes();
    bytes
        .iter()
        .enumerate()
        .filter(|&(index, &byte)| {
            byte == b'\n' || (byte == b'\r' && bytes.get(index + 1) != Some(&b'\n'))
        })
        .count()
}

impl EditorNotification {
    pub fn is_awaited(&self) -> bool {
        matches!(
            self,
            Self::FileBeforeSave(_)
                | Self::FileBeforeClose(_)
                | Self::FileBeforeRename(_)
                | Self::FileBeforeDelete(_)
                | Self::BeforeShutdown
                | Self::Shutdown
        )
    }

    pub(crate) fn invalidates_text(&self) -> bool {
        matches!(
            self,
            Self::Modified { .. } | Self::BufferActivated(_) | Self::GloballyModified(_)
        )
    }

    pub fn into_native(self, modified_mask: i32) -> Vec<NativeNotification> {
        let simple = match self {
            Self::Modified {
                view,
                position,
                inserted,
                deleted,
                line,
                origin,
            } => {
                let origin = match origin {
                    ModificationOrigin::User => sci::PERFORMED_USER,
                    ModificationOrigin::Undo => sci::PERFORMED_UNDO,
                    ModificationOrigin::Redo => sci::PERFORMED_REDO,
                };
                let part = |kind: i32, text: String, sign: i64| {
                    (!text.is_empty() && modified_mask & kind != 0).then(|| NativeNotification {
                        position: position as i64,
                        modification: kind | origin,
                        length: text.len() as i64,
                        lines_added: sign * line_breaks(&text) as i64,
                        line: line as i64,
                        text: Some(text.into_bytes()),
                        ..NativeNotification::view(view, sci::notify::MODIFIED)
                    })
                };
                return [
                    part(sci::MOD_DELETE_TEXT, deleted, -1),
                    part(sci::MOD_INSERT_TEXT, inserted, 1),
                ]
                .into_iter()
                .flatten()
                .collect();
            }
            Self::Ready => NativeNotification::host(msg::notify::READY, 0),
            Self::FileBeforeLoad => NativeNotification::host(msg::notify::FILE_BEFORE_LOAD, 0),
            Self::FileLoadFailed(id) => {
                NativeNotification::host(msg::notify::FILE_LOAD_FAILED, id.0)
            }
            Self::FileBeforeOpen(id) => {
                NativeNotification::host(msg::notify::FILE_BEFORE_OPEN, id.0)
            }
            Self::FileOpened(id) => NativeNotification::host(msg::notify::FILE_OPENED, id.0),
            Self::FileBeforeClose(id) => {
                NativeNotification::host(msg::notify::FILE_BEFORE_CLOSE, id.0)
            }
            Self::FileClosed(id) => NativeNotification::host(msg::notify::FILE_CLOSED, id.0),
            Self::FileBeforeSave(id) => {
                NativeNotification::host(msg::notify::FILE_BEFORE_SAVE, id.0)
            }
            Self::FileSaved(id) => NativeNotification::host(msg::notify::FILE_SAVED, id.0),
            Self::FileBeforeRename(id) => {
                NativeNotification::host(msg::notify::FILE_BEFORE_RENAME, id.0)
            }
            Self::FileRenameCancelled(id) => {
                NativeNotification::host(msg::notify::FILE_RENAME_CANCELLED, id.0)
            }
            Self::FileRenamed(id) => NativeNotification::host(msg::notify::FILE_RENAMED, id.0),
            Self::FileBeforeDelete(id) => {
                NativeNotification::host(msg::notify::FILE_BEFORE_DELETE, id.0)
            }
            Self::FileDeleteFailed(id) => {
                NativeNotification::host(msg::notify::FILE_DELETE_FAILED, id.0)
            }
            Self::FileDeleted(id) => NativeNotification::host(msg::notify::FILE_DELETED, id.0),
            Self::SnapshotLoaded(id) => {
                NativeNotification::host(msg::notify::SNAPSHOT_LOADED, id.0)
            }
            Self::BufferActivated(id) => {
                NativeNotification::host(msg::notify::BUFFER_ACTIVATED, id.0)
            }
            Self::LanguageChanged(id) => {
                NativeNotification::host(msg::notify::LANGUAGE_CHANGED, id.0)
            }
            Self::StylesUpdated(id) => NativeNotification::host(msg::notify::STYLES_UPDATED, id.0),
            Self::ReadOnlyChanged {
                buffer,
                read_only,
                dirty,
            } => NativeNotification::from_buffer(
                msg::notify::READ_ONLY_CHANGED,
                buffer,
                u64::from(read_only) | u64::from(dirty) << 1,
            ),
            Self::DocumentOrderChanged { buffer, index } => NativeNotification::from_buffer(
                msg::notify::DOCUMENT_ORDER_CHANGED,
                BufferId(index as u64),
                buffer.0,
            ),
            Self::GloballyModified(id) => {
                NativeNotification::from_buffer(msg::notify::GLOBALLY_MODIFIED, id, 0)
            }
            Self::DarkModeChanged(_) => NativeNotification::host(msg::notify::DARK_MODE_CHANGED, 0),
            Self::UiLanguageChanged => {
                NativeNotification::host(msg::notify::UI_LANGUAGE_CHANGED, 0)
            }
            Self::CommandLine(text) => NativeNotification {
                text: Some(text.into_bytes()),
                ..NativeNotification::host(msg::notify::COMMAND_LINE, 0)
            },
            Self::BeforeShutdown => NativeNotification::host(msg::notify::BEFORE_SHUTDOWN, 0),
            Self::ShutdownCancelled => NativeNotification::host(msg::notify::SHUTDOWN_CANCELLED, 0),
            Self::Shutdown => NativeNotification::host(msg::notify::SHUTDOWN, 0),
            Self::UpdateUi { view, changes } => NativeNotification {
                updated: changes.bits(),
                ..NativeNotification::view(view, sci::notify::UPDATE_UI)
            },
            Self::SelectionChanged(view) => NativeNotification {
                updated: UiChanges {
                    selection: true,
                    ..UiChanges::default()
                }
                .bits(),
                ..NativeNotification::view(view, sci::notify::UPDATE_UI)
            },
            Self::CharAdded { view, character } => NativeNotification {
                ch: character as i32,
                ..NativeNotification::view(view, sci::notify::CHAR_ADDED)
            },
            Self::SavePointReached(view) => {
                NativeNotification::view(view, sci::notify::SAVE_POINT_REACHED)
            }
            Self::SavePointLeft(view) => {
                NativeNotification::view(view, sci::notify::SAVE_POINT_LEFT)
            }
            Self::ReadOnlyEditAttempt(view) => {
                NativeNotification::view(view, sci::notify::MODIFY_ATTEMPT_READ_ONLY)
            }
            Self::DoubleClick {
                view,
                position,
                line,
                modifiers,
            } => NativeNotification {
                position: position as i64,
                line: line as i64,
                modifiers: modifiers.bits(),
                ..NativeNotification::view(view, sci::notify::DOUBLE_CLICK)
            },
            Self::MarginClick {
                view,
                position,
                margin,
                modifiers,
            } => NativeNotification {
                position: position as i64,
                margin: margin as i32,
                modifiers: modifiers.bits(),
                ..NativeNotification::view(view, sci::notify::MARGIN_CLICK)
            },
            Self::IndicatorClick {
                view,
                position,
                modifiers,
            } => NativeNotification {
                position: position as i64,
                modifiers: modifiers.bits(),
                ..NativeNotification::view(view, sci::notify::INDICATOR_CLICK)
            },
            Self::CallTipClick { view, position } => NativeNotification {
                position: position as i64,
                ..NativeNotification::view(view, sci::notify::CALL_TIP_CLICK)
            },
            Self::CompletionSelected {
                view,
                position,
                text,
            } => NativeNotification {
                position: position as i64,
                text: Some(text.into_bytes()),
                ..NativeNotification::view(view, sci::notify::COMPLETION_SELECTION)
            },
            Self::CompletionCancelled(view) => {
                NativeNotification::view(view, sci::notify::COMPLETION_CANCELLED)
            }
            Self::UserListSelected {
                view,
                list,
                position,
                text,
            } => NativeNotification {
                position: position as i64,
                list_type: list,
                text: Some(text.into_bytes()),
                ..NativeNotification::view(view, sci::notify::USER_LIST_SELECTION)
            },
            Self::Zoom(view) => NativeNotification::view(view, sci::notify::ZOOM),
            Self::FocusGained(view) => NativeNotification::view(view, sci::notify::FOCUS_IN),
            Self::FocusLost(view) => NativeNotification::view(view, sci::notify::FOCUS_OUT),
        };
        vec![simple]
    }
}
