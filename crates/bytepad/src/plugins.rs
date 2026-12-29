use crate::{
    app::{App, Tone},
    command::{Action, Command, MarkAction},
    settings::{Paths, Settings},
    shortcut::Shortcut,
};
use bytepad_core::{
    document::{Document, DocumentId, Pane},
    encoding,
    history::EditKind,
    selection::{Selection, Selections},
    text::{self, Eol},
    transaction::{Bias, Transaction},
};
use bytepad_i18n::t;
use bytepad_plugin_api::{
    BufferId, BufferInfo, CommandId, CompletionList, EditorNotification, Encoding, HostCommand,
    HostConfig, Language, LoadFailure, NotificationTicket, Panel, PluginClient, PluginEvent,
    PluginInfo, StatusField, TextPort, ViewId, ViewPort, WorkspacePort,
    host_messages::BOOKMARK_MARKER,
};
use eframe::egui;
use std::{
    ops::Range,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const BUDGET: Duration = Duration::from_millis(12);
const APPROVAL: Duration = Duration::from_millis(400);

#[derive(Clone, Debug)]
pub enum Notice {
    Opened(DocumentId),
    BeforeSave(DocumentId),
    Saved(DocumentId),
    Closing(DocumentId),
    Closed(DocumentId),
    Activated(DocumentId),
    Language(DocumentId),
    Theme(bool),
    Typed(char),
    ListChosen(i32, String),
}

pub struct PluginHost {
    client: PluginClient,
    ready: bool,
    pub failures: Vec<(String, String)>,
    pub status: Option<String>,
    selection: Option<(DocumentId, Selections)>,
    modified: Option<(DocumentId, bool)>,
}

pub fn host_path() -> Option<PathBuf> {
    let directory = std::env::current_exe().ok()?.parent()?.to_owned();
    Some(directory.join("bytepad-plugin-host.exe")).filter(|p| p.is_file())
}

pub fn find_launcher(settings: &Settings) -> Option<PathBuf> {
    if let Some(launcher) = &settings.plugin_launcher {
        return Some(launcher.clone());
    }
    let search = std::env::var_os("PATH")?;
    std::env::split_paths(&search)
        .map(|p| p.join("wine"))
        .find(|p| p.is_file())
}

pub fn installed(paths: &Paths) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(paths.plugins()) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| {
            paths
                .plugins()
                .join(name)
                .join(format!("{name}.dll"))
                .is_file()
        })
        .collect();
    names.sort();
    names
}

impl PluginHost {
    pub fn start(
        paths: &Paths,
        settings: &Settings,
        dark: bool,
        ctx: &egui::Context,
    ) -> Option<Self> {
        if installed(paths).is_empty() {
            return None;
        }
        let launcher = if cfg!(windows) {
            None
        } else {
            Some(find_launcher(settings)?)
        };
        std::fs::create_dir_all(paths.plugin_config()).ok()?;
        let config = HostConfig {
            host: host_path()?,
            launcher,
            plugins_dir: paths.plugins(),
            config_dir: paths.plugin_config(),
            settings_dir: paths.config.clone(),
            app_path: std::env::current_exe().ok()?,
            locale: bytepad_i18n::current().code.into(),
            dark,
            disabled: Vec::new(),
        };
        let ctx = ctx.clone();
        let client = PluginClient::spawn(config, Box::new(move || ctx.request_repaint())).ok()?;
        Some(Self {
            client,
            ready: false,
            failures: Vec::new(),
            status: None,
            selection: None,
            modified: None,
        })
    }

    pub fn list(&self) -> &[PluginInfo] {
        self.client.plugins()
    }

    pub fn run(&mut self, id: u32) {
        self.client.run_command(CommandId(id as i32));
    }

    pub fn stop(self) {
        self.client.shutdown();
    }
}

pub fn shortcut_label(shortcut: &bytepad_plugin_api::Shortcut) -> Option<String> {
    let key = egui::Key::from_name(&char::from(shortcut.key).to_string()).or_else(|| {
        (0x70..0x7C)
            .contains(&shortcut.key)
            .then(|| egui::Key::from_name(&format!("F{}", shortcut.key - 0x6F)))
            .flatten()
    })?;
    let modifiers = egui::Modifiers {
        alt: shortcut.alt,
        ctrl: false,
        shift: shortcut.shift,
        mac_cmd: false,
        command: shortcut.ctrl,
    };
    Some(Shortcut { modifiers, key }.label())
}

fn failure_text(reason: &LoadFailure) -> String {
    match reason {
        LoadFailure::NotALibrary => t!("plugin.not_library").into(),
        LoadFailure::WrongArchitecture { expected, found } => {
            t!(
                "plugin.architecture",
                expected = format!("{expected:?}"),
                found = format!("{found:?}")
            )
        }
        LoadFailure::System(code) => t!("plugin.system", code = code),
        LoadFailure::NotUnicode => t!("plugin.not_unicode").into(),
        LoadFailure::MissingExport(name) => t!("plugin.missing_export", name = name),
        LoadFailure::NoCommands => t!("plugin.no_commands").into(),
    }
}

fn buffer(id: DocumentId) -> BufferId {
    BufferId(id.0)
}

fn view_of(pane: Pane) -> ViewId {
    match pane {
        Pane::Main => ViewId::Main,
        Pane::Second => ViewId::Second,
    }
}

fn pane_of(view: ViewId) -> Pane {
    match view {
        ViewId::Main => Pane::Main,
        ViewId::Second => Pane::Second,
    }
}

impl App {
    pub fn notify(&mut self, notice: Notice) {
        let Some(plugins) = self.plugins.as_mut().filter(|p| p.ready) else {
            return;
        };
        let view = view_of(self.focused);
        let notification = match notice {
            Notice::Opened(id) => EditorNotification::FileOpened(buffer(id)),
            Notice::BeforeSave(id) => EditorNotification::FileBeforeSave(buffer(id)),
            Notice::Saved(id) => EditorNotification::FileSaved(buffer(id)),
            Notice::Closing(id) => EditorNotification::FileBeforeClose(buffer(id)),
            Notice::Closed(id) => EditorNotification::FileClosed(buffer(id)),
            Notice::Activated(id) => EditorNotification::BufferActivated(buffer(id)),
            Notice::Language(id) => EditorNotification::LanguageChanged(buffer(id)),
            Notice::Theme(dark) => EditorNotification::DarkModeChanged(dark),
            Notice::Typed(character) => EditorNotification::CharAdded { view, character },
            Notice::ListChosen(list, text) => EditorNotification::UserListSelected {
                view,
                list,
                position: 0,
                text,
            },
        };
        if let Some(ticket) = plugins.client.notify(notification) {
            self.await_plugins(ticket);
        }
    }

    pub fn notify_activation(&mut self) {
        if let Some(id) = self.current_id() {
            self.notify(Notice::Activated(id));
        }
    }

    fn await_plugins(&mut self, ticket: NotificationTicket) {
        let deadline = Instant::now() + APPROVAL;
        while Instant::now() < deadline {
            if self
                .poll_events()
                .contains(&PluginEvent::NotificationHandled(ticket))
            {
                return;
            }
            if self.plugins.is_none() {
                return;
            }
        }
    }

    fn changes(&mut self) -> Vec<EditorNotification> {
        let mut out = Vec::new();
        for pane in Pane::ALL {
            let Some(id) = self.panes[pane as usize].current() else {
                continue;
            };
            let Some(open) = self.docs.get_mut(&id) else {
                continue;
            };
            for tx in open.doc.take_journal() {
                for change in tx.changes().iter().rev() {
                    out.push(EditorNotification::Modified {
                        view: view_of(pane),
                        position: change.start_byte(),
                        inserted: change.inserted().to_owned(),
                        deleted: change.removed().to_owned(),
                        line: change.start_line(),
                        origin: Default::default(),
                    });
                }
            }
        }
        out
    }

    pub fn poll_plugins(&mut self) {
        if self.plugins.is_none() {
            return;
        }
        let changes = self.changes();
        let state = self.current().map(|open| {
            let id = open.doc.id();
            (
                (id, open.doc.selections(self.focused).clone()),
                (id, open.doc.is_modified()),
            )
        });
        let view = view_of(self.focused);
        if let Some(plugins) = self.plugins.as_mut().filter(|p| p.ready) {
            for change in changes {
                plugins.client.notify(change);
            }
            if let Some((selection, modified)) = state {
                if plugins.selection.as_ref() != Some(&selection) {
                    plugins.selection = Some(selection);
                    plugins
                        .client
                        .notify(EditorNotification::SelectionChanged(view));
                }
                if plugins.modified != Some(modified) {
                    let left = modified.1;
                    plugins.modified = Some(modified);
                    plugins.client.notify(if left {
                        EditorNotification::SavePointLeft(view)
                    } else {
                        EditorNotification::SavePointReached(view)
                    });
                }
            }
        }
        self.poll_events();
    }

    fn poll_events(&mut self) -> Vec<PluginEvent> {
        let Some(mut plugins) = self.plugins.take() else {
            return Vec::new();
        };
        let events = plugins.client.poll(&mut Port { app: self }, BUDGET);
        let mut alive = true;
        for event in &events {
            match event {
                PluginEvent::Ready => {
                    plugins.ready = true;
                    plugins.client.notify(EditorNotification::Ready);
                }
                PluginEvent::LoadFailed { file, reason } => {
                    plugins.failures.push((file.clone(), failure_text(reason)));
                }
                PluginEvent::IncompatibleHost { .. } => {
                    self.toast(Tone::Error, t!("plugin.incompatible"));
                    alive = false;
                }
                PluginEvent::Crashed { plugin } => {
                    let name = plugin.clone().unwrap_or_else(|| "?".into());
                    self.toast(Tone::Error, t!("plugin.crashed", name = name));
                    alive = false;
                }
                PluginEvent::StatusText { text, .. } => plugins.status = Some(text.clone()),
                _ => {}
            }
        }
        if alive {
            self.plugins = Some(plugins);
        } else {
            plugins.stop();
        }
        events
    }
}

struct Port<'a> {
    app: &'a mut App,
}

impl Port<'_> {
    fn id(&self, view: ViewId) -> Option<DocumentId> {
        self.app.panes[pane_of(view) as usize].current()
    }

    fn doc(&self, view: ViewId) -> Option<&Document> {
        self.app.docs.get(&self.id(view)?).map(|open| &open.doc)
    }

    fn with<R: Default>(&mut self, view: ViewId, f: impl FnOnce(&mut Document, Pane) -> R) -> R {
        let id = self.id(view);
        let open = id.and_then(|id| self.app.docs.get_mut(&id));
        open.map(|open| f(&mut open.doc, pane_of(view)))
            .unwrap_or_default()
    }

    fn act(&mut self, action: Action) {
        let ctx = self.app.jobs_ctx();
        self.app.run(&ctx, action.into());
    }

    fn document(&self, id: BufferId) -> Option<DocumentId> {
        let id = DocumentId(id.0);
        self.app.docs.contains_key(&id).then_some(id)
    }
}

fn to_char(doc: &Document, byte: usize) -> usize {
    doc.rope().byte_to_char(byte.min(doc.rope().len_bytes()))
}

fn eol_out(eol: Eol) -> bytepad_plugin_api::Eol {
    match eol {
        Eol::Crlf => bytepad_plugin_api::Eol::CrLf,
        Eol::Lf => bytepad_plugin_api::Eol::Lf,
        Eol::Cr => bytepad_plugin_api::Eol::Cr,
    }
}

fn eol_in(eol: bytepad_plugin_api::Eol) -> Eol {
    match eol {
        bytepad_plugin_api::Eol::CrLf => Eol::Crlf,
        bytepad_plugin_api::Eol::Lf => Eol::Lf,
        bytepad_plugin_api::Eol::Cr => Eol::Cr,
    }
}

const ENCODINGS: [(Encoding, &str); 6] = [
    (Encoding::Utf8, "utf-8"),
    (Encoding::Utf8Bom, "utf-8-bom"),
    (Encoding::Utf16LeBom, "utf-16le-bom"),
    (Encoding::Utf16BeBom, "utf-16be-bom"),
    (Encoding::Utf16Le, "utf-16le"),
    (Encoding::Utf16Be, "utf-16be"),
];

impl TextPort for Port<'_> {
    fn length(&self, view: ViewId) -> usize {
        self.doc(view).map_or(0, |d| d.rope().len_bytes())
    }

    fn text(&self, view: ViewId, range: Range<usize>) -> String {
        self.doc(view).map_or_else(String::new, |d| {
            d.slice(to_char(d, range.start)..to_char(d, range.end))
        })
    }

    fn floor_boundary(&self, view: ViewId, position: usize) -> usize {
        self.doc(view)
            .map_or(0, |d| d.rope().char_to_byte(to_char(d, position)))
    }

    fn line_count(&self, view: ViewId) -> usize {
        self.doc(view).map_or(1, |d| d.rope().len_lines())
    }

    fn line_from_position(&self, view: ViewId, position: usize) -> usize {
        self.doc(view).map_or(0, |d| {
            d.rope().byte_to_line(position.min(d.rope().len_bytes()))
        })
    }

    fn position_from_line(&self, view: ViewId, line: usize) -> usize {
        self.doc(view)
            .map_or(0, |d| d.rope().line_to_byte(line.min(d.rope().len_lines())))
    }

    fn line_end_position(&self, view: ViewId, line: usize) -> usize {
        self.doc(view)
            .map_or(0, |d| d.rope().char_to_byte(text::line_end(d.rope(), line)))
    }

    fn selections(&self, view: ViewId) -> Vec<(usize, usize)> {
        let Some(doc) = self.doc(view) else {
            return vec![(0, 0)];
        };
        let byte = |at: usize| doc.rope().char_to_byte(at.min(doc.len()));
        doc.selections(pane_of(view))
            .iter()
            .map(|s| (byte(s.anchor), byte(s.head)))
            .collect()
    }

    fn main_selection(&self, view: ViewId) -> usize {
        self.doc(view)
            .map_or(0, |d| d.selections(pane_of(view)).primary_index())
    }

    fn set_selections(&mut self, view: ViewId, selections: Vec<(usize, usize)>, main: usize) {
        self.with(view, |doc, pane| {
            let ranges = selections
                .into_iter()
                .map(|(anchor, head)| Selection::new(to_char(doc, anchor), to_char(doc, head)))
                .collect();
            doc.set_selections(pane, Selections::from_ranges(ranges, main));
        });
    }

    fn replace(&mut self, view: ViewId, range: Range<usize>, text: &str) {
        self.with(view, |doc, pane| {
            let tx = Transaction::replace(
                doc.rope(),
                to_char(doc, range.start),
                to_char(doc, range.end),
                text,
            );
            let after = doc.selections(pane).mapped(&tx, Bias::Before);
            doc.apply(pane, tx, Some(after), EditKind::Other);
        });
    }

    fn begin_undo(&mut self, view: ViewId) {
        self.with(view, |doc, _| doc.begin_group());
    }

    fn end_undo(&mut self, view: ViewId) {
        self.with(view, |doc, _| doc.end_group());
    }

    fn undo(&mut self, view: ViewId) {
        self.with(view, |doc, pane| doc.undo(pane));
    }

    fn redo(&mut self, view: ViewId) {
        self.with(view, |doc, pane| doc.redo(pane));
    }

    fn can_undo(&self, view: ViewId) -> bool {
        self.doc(view).is_some_and(Document::can_undo)
    }

    fn can_redo(&self, view: ViewId) -> bool {
        self.doc(view).is_some_and(Document::can_redo)
    }

    fn read_only(&self, view: ViewId) -> bool {
        self.doc(view).is_some_and(Document::is_read_only)
    }

    fn set_read_only(&mut self, view: ViewId, read_only: bool) {
        self.with(view, |doc, _| doc.user_read_only = read_only);
    }

    fn modified(&self, view: ViewId) -> bool {
        self.doc(view).is_some_and(Document::is_modified)
    }

    fn set_save_point(&mut self, view: ViewId) {
        self.with(view, |doc, _| doc.mark_saved());
    }

    fn clear_undo_history(&mut self, view: ViewId) {
        self.with(view, |doc, _| doc.clear_history());
    }

    fn eol(&self, view: ViewId) -> bytepad_plugin_api::Eol {
        eol_out(self.doc(view).map_or_else(Eol::native, |d| d.eol))
    }

    fn set_eol(&mut self, view: ViewId, eol: bytepad_plugin_api::Eol) {
        self.with(view, |doc, _| doc.eol = eol_in(eol));
    }

    fn tab_width(&self, _: ViewId) -> usize {
        self.app.indent().width
    }

    fn use_tabs(&self, _: ViewId) -> bool {
        !self.app.indent().use_spaces
    }

    fn clipboard(&mut self) -> Option<String> {
        crate::platform::clipboard_text()
    }

    fn set_clipboard(&mut self, text: String) {
        self.app.copy_text(text);
    }
}

impl ViewPort for Port<'_> {
    fn first_visible_line(&self, view: ViewId) -> usize {
        self.doc(view)
            .map_or(0, |d| d.view(pane_of(view)).scroll.1 as usize)
    }

    fn set_first_visible_line(&mut self, view: ViewId, line: usize) {
        self.with(view, |doc, pane| doc.view_mut(pane).scroll.1 = line as f64);
    }

    fn lines_on_screen(&self, view: ViewId) -> usize {
        self.app.panes[pane_of(view) as usize].view.rows_visible
    }

    fn scroll_to_caret(&mut self, view: ViewId) {
        self.app.panes[pane_of(view) as usize].view.reveal();
    }

    fn zoom(&self, _: ViewId) -> i32 {
        self.app.settings.zoom
    }

    fn set_zoom(&mut self, _: ViewId, zoom: i32) {
        self.app.settings.zoom = zoom.clamp(-10, 40);
    }

    fn wrap(&self, _: ViewId) -> bool {
        self.app.settings.word_wrap
    }

    fn set_wrap(&mut self, _: ViewId, wrap: bool) {
        self.app.settings.word_wrap = wrap;
    }

    fn show_whitespace(&self, _: ViewId) -> bool {
        self.app.settings.show_spaces
    }

    fn set_show_whitespace(&mut self, _: ViewId, show: bool) {
        self.app.settings.show_spaces = show;
    }

    fn show_eol(&self, _: ViewId) -> bool {
        self.app.settings.show_eol
    }

    fn set_show_eol(&mut self, _: ViewId, show: bool) {
        self.app.settings.show_eol = show;
    }

    fn overtype(&self, _: ViewId) -> bool {
        self.app.overtype
    }

    fn set_overtype(&mut self, _: ViewId, overtype: bool) {
        self.app.overtype = overtype;
    }

    fn focused(&self, view: ViewId) -> bool {
        self.app.focused == pane_of(view)
    }

    fn focus(&mut self, view: ViewId) {
        let pane = pane_of(view);
        self.app
            .activate(pane, self.app.panes[pane as usize].active);
    }

    fn markers(&self, view: ViewId, line: usize) -> u32 {
        self.doc(view)
            .map_or(0, |d| u32::from(d.is_bookmarked(line)) << BOOKMARK_MARKER)
    }

    fn set_markers(&mut self, view: ViewId, line: usize, mask: u32) {
        let wanted = mask >> BOOKMARK_MARKER & 1 == 1;
        self.with(view, |doc, _| {
            if line < doc.rope().len_lines() && doc.is_bookmarked(line) != wanted {
                doc.toggle_bookmark(line);
            }
        });
    }

    fn default_colors(&self) -> (u32, u32) {
        let pack =
            |c: egui::Color32| u32::from(c.r()) | u32::from(c.g()) << 8 | u32::from(c.b()) << 16;
        (pack(self.app.theme.text), pack(self.app.theme.editor))
    }

    fn line_visible(&self, view: ViewId, line: usize) -> bool {
        let open = self.id(view).and_then(|id| self.app.docs.get(&id));
        open.is_none_or(|open| open.map(pane_of(view)).is_visible(line))
    }

    fn reveal_line(&mut self, view: ViewId, line: usize) {
        if let Some(open) = self.id(view).and_then(|id| self.app.docs.get_mut(&id))
            && line < open.doc.rope().len_lines()
        {
            open.reveal_line(pane_of(view), line);
        }
    }

    fn show_completion(&mut self, view: ViewId, list: CompletionList) {
        let head = self
            .doc(view)
            .map_or(0, |d| d.selections(pane_of(view)).primary().head);
        if list.items.is_empty() {
            return;
        }
        self.app.completion = Some(crate::app::completion::Popup {
            items: list.items,
            selected: 0,
            start: head.saturating_sub(list.typed),
            source: crate::app::completion::Source::Words,
            plugin_list: list.user_list,
        });
    }

    fn cancel_completion(&mut self, _: ViewId) {
        self.app.completion = None;
    }

    fn accept_completion(&mut self, _: ViewId) {
        self.app.accept_completion();
    }

    fn completion(&self, _: ViewId) -> Option<String> {
        self.app
            .completion
            .as_ref()
            .and_then(|p| p.items.get(p.selected).cloned())
    }

    fn show_call_tip(&mut self, _: ViewId, _: usize, text: &str) {
        self.app.hint = Some(crate::app::completion::Hint {
            signatures: vec![text.to_owned()],
            index: 0,
            argument: usize::MAX,
        });
    }

    fn cancel_call_tip(&mut self, _: ViewId) {
        self.app.hint = None;
    }

    fn call_tip_active(&self, _: ViewId) -> bool {
        self.app.hint.is_some()
    }
}

fn alias(name: &str) -> Option<Command> {
    let action = match name {
        "new-file" => Action::New,
        "open-file" => Action::Open,
        "close-file" => Action::Close,
        "close-all-to-left" => Action::CloseLeft,
        "close-all-to-right" => Action::CloseRight,
        "print-now" => Action::Print,
        "save-copy-as" => Action::SaveCopy,
        "delete-file" => Action::Trash,
        "rename-file" => Action::Rename,
        "open-containing-folder" => Action::OpenContaining,
        "open-alternate-terminal" => Action::OpenTerminal,
        "restore-last-closed" => Action::RestoreClosed,
        "open-folder-as-workspace" => Action::OpenFolder,
        "open-in-default-viewer" => Action::OpenDefault,
        "indent" => Action::IndentMore,
        "unindent" => Action::IndentLess,
        "upper-case" => Action::CaseUpper,
        "lower-case" => Action::CaseLower,
        "proper-case" => Action::CaseProper,
        "proper-case-blend" => Action::CaseProperBlend,
        "sentence-case" => Action::CaseSentence,
        "sentence-case-blend" => Action::CaseSentenceBlend,
        "invert-case" => Action::CaseInvert,
        "random-case" => Action::CaseRandom,
        "toggle-line-comment" => Action::CommentToggle,
        "set-line-comment" => Action::CommentAdd,
        "remove-line-comment" => Action::CommentRemove,
        "remove-block-comment" => Action::BlockUncomment,
        "trim-all" => Action::TrimAndJoin,
        "leading-spaces-to-tabs" => Action::SpacesToTabsLeading,
        "toggle-read-only" => Action::ReadOnly,
        "toggle-file-read-only" => Action::FileReadOnly,
        "copy-full-path" => Action::CopyPath,
        "copy-file-name" => Action::CopyName,
        "copy-directory" => Action::CopyDir,
        "clipboard-history" => Action::ClipboardPanel,
        "remove-empty-lines" => Action::RemoveEmpty,
        "remove-blank-lines" => Action::RemoveBlank,
        "insert-line-above" => Action::InsertAbove,
        "insert-line-below" => Action::InsertBelow,
        "remove-consecutive-duplicates" => Action::RemoveConsecutive,
        "remove-duplicate-lines" => Action::RemoveDuplicates,
        "sort-lexical-ascending" => Action::SortLexAsc,
        "sort-lexical-descending" => Action::SortLexDesc,
        "sort-caseless-ascending" => Action::SortCaseAsc,
        "sort-caseless-descending" => Action::SortCaseDesc,
        "sort-locale-ascending" => Action::SortLocaleAsc,
        "sort-locale-descending" => Action::SortLocaleDesc,
        "sort-integer-ascending" => Action::SortIntAsc,
        "sort-integer-descending" => Action::SortIntDesc,
        "sort-decimal-comma-ascending" => Action::SortCommaAsc,
        "sort-decimal-comma-descending" => Action::SortCommaDesc,
        "sort-decimal-dot-ascending" => Action::SortDotAsc,
        "sort-decimal-dot-descending" => Action::SortDotDesc,
        "sort-length-ascending" => Action::SortLenAsc,
        "sort-length-descending" => Action::SortLenDesc,
        "sort-random" => Action::ShuffleLines,
        "insert-short-date" | "insert-custom-date" => Action::InsertDateShort,
        "insert-long-date" => Action::InsertDateLong,
        "open-selected-file" => Action::OpenSelection,
        "search-on-internet" => Action::SearchWeb,
        "select-all-occurrences" => Action::MultiSelectAll,
        "select-next-occurrence" => Action::MultiSelectNext,
        "undo-last-occurrence" => Action::MultiSelectUndo,
        "skip-occurrence" => Action::MultiSelectSkip,
        "function-completion" => Action::CompleteFunction,
        "word-completion" => Action::CompleteWord,
        "path-completion" => Action::CompletePath,
        "start-recording" | "stop-recording" => Action::MacroRecord,
        "play-macro" => Action::MacroPlay,
        "save-macro" => Action::MacroSave,
        "run-macro-multiple" => Action::MacroRepeat,
        "go-to-line" => Action::GoTo,
        "go-to-matching-brace" => Action::GoToBrace,
        "select-between-braces" => Action::SelectBrace,
        "find-next-volatile" => Action::FindNext,
        "find-previous-volatile" => Action::FindPrevious,
        "select-and-find-next" => Action::SelectFindNext,
        "select-and-find-previous" => Action::SelectFindPrevious,
        "cut-bookmarked-lines" => Action::CutBookmarked,
        "copy-bookmarked-lines" => Action::CopyBookmarked,
        "paste-to-bookmarked-lines" => Action::PasteBookmarked,
        "delete-bookmarked-lines" => Action::RemoveBookmarked,
        "delete-unbookmarked-lines" => Action::RemoveUnbookmarked,
        "mark" => Action::MarkDialog,
        "clear-all-styles" => Action::ClearMarks,
        "find-characters-in-range" => Action::FindCharacters,
        "next-search-result" => Action::NextResult,
        "previous-search-result" => Action::PreviousResult,
        "search-results" => Action::ResultsPanel,
        "clear-change-history" => Action::ClearChanges,
        "show-whitespace" => Action::ShowSpaces,
        "sync-vertical-scroll" => Action::SyncVertical,
        "sync-horizontal-scroll" => Action::SyncHorizontal,
        "folder-panel" => Action::WorkspacePanel,
        "project-panel1" | "project-panel2" | "project-panel3" => Action::ProjectPanel,
        "focus-other-view" => Action::FocusOther,
        "move-to-other-view" => Action::MoveToOther,
        "clone-to-other-view" => Action::CloneToOther,
        "move-to-new-instance" => Action::MoveToInstance,
        "open-in-new-instance" => Action::OpenInInstance,
        "follow-file" => Action::Monitor,
        "convert-to-cr-lf" => Action::EolCrlf,
        "convert-to-lf" => Action::EolLf,
        "convert-to-cr" => Action::EolCr,
        "style-settings" => Action::StyleConfigurator,
        "user-language-editor" => Action::DefineLanguage,
        "shortcut-settings" => Action::ShortcutMapper,
        "encode-utf8" => return Some(Command::SetEncoding("utf-8".into())),
        "encode-utf8-bom" => return Some(Command::SetEncoding("utf-8-bom".into())),
        "encode-utf16-be" => return Some(Command::SetEncoding("utf-16be-bom".into())),
        "encode-utf16-le" => return Some(Command::SetEncoding("utf-16le-bom".into())),
        "convert-to-legacy" => return Some(Command::ConvertEncoding("windows-1252".into())),
        "convert-to-utf8" => return Some(Command::ConvertEncoding("utf-8".into())),
        "convert-to-utf8-bom" => return Some(Command::ConvertEncoding("utf-8-bom".into())),
        "convert-to-utf16-be" => return Some(Command::ConvertEncoding("utf-16be-bom".into())),
        "convert-to-utf16-le" => return Some(Command::ConvertEncoding("utf-16le-bom".into())),
        _ => {
            let style = name
                .strip_prefix("mark-all-style")
                .map(|n| (MarkAction::All, n));
            let clear = name
                .strip_prefix("clear-style")
                .map(|n| (MarkAction::Clear, n));
            let (action, number) = style.or(clear)?;
            return Some(Command::Mark(
                action,
                number.parse::<u8>().ok()?.checked_sub(1)?,
            ));
        }
    };
    Some(action.into())
}

fn translate(command: HostCommand) -> Option<Command> {
    match command {
        HostCommand::FoldLevel(level) => Some(Command::FoldLevel(level)),
        HostCommand::UnfoldLevel(level) => Some(Command::UnfoldLevel(level)),
        HostCommand::SelectTab(n) => Some(Command::SelectTab(n.max(1))),
        HostCommand::SetLanguage(language) => {
            Some(Command::SetLanguage(language.name().to_lowercase()))
        }
        HostCommand::SetUserLanguage(_) | HostCommand::SetCharacterSet(_) => None,
        named => {
            let id = named.name().replace('-', "_");
            let same = Action::ALL.iter().copied().find(|a| a.id() == id);
            same.map(Command::Action).or_else(|| alias(named.name()))
        }
    }
}

impl WorkspacePort for Port<'_> {
    fn active_view(&self) -> ViewId {
        view_of(self.app.focused)
    }

    fn active_buffer(&self) -> BufferId {
        self.app.current_id().map(buffer).unwrap_or_default()
    }

    fn buffers(&self, view: ViewId) -> Vec<BufferId> {
        self.app.panes[pane_of(view) as usize]
            .tabs
            .iter()
            .copied()
            .map(buffer)
            .collect()
    }

    fn active_index(&self, view: ViewId) -> Option<usize> {
        let pane = &self.app.panes[pane_of(view) as usize];
        pane.current().map(|_| pane.active)
    }

    fn buffer_info(&self, id: BufferId) -> Option<BufferInfo> {
        let doc = &self.app.docs.get(&self.document(id)?)?.doc;
        let encoding = ENCODINGS
            .iter()
            .find(|e| e.1 == doc.encoding.id)
            .map_or(Encoding::Legacy, |e| e.0);
        let path = doc.path.as_ref().map(|p| p.display().to_string());
        Some(BufferInfo {
            untitled: path.is_none(),
            path: path.unwrap_or_else(|| doc.title.clone()),
            language: Language::from_name(&doc.language).unwrap_or(Language::PLAIN),
            encoding,
            eol: eol_out(doc.eol),
            dirty: doc.is_modified(),
            read_only: doc.is_read_only(),
        })
    }

    fn open(&mut self, path: &str) -> bool {
        self.app.open_path(Path::new(path)).is_some()
    }

    fn activate(&mut self, view: ViewId, index: usize) -> bool {
        let pane = pane_of(view);
        let exists = index < self.app.panes[pane as usize].tabs.len();
        self.app.activate(pane, index);
        exists
    }

    fn save(&mut self, id: BufferId) -> bool {
        self.document(id).is_some_and(|id| self.app.save(id))
    }

    fn save_all(&mut self) -> bool {
        self.app.save_all();
        true
    }

    fn save_as(&mut self, id: BufferId, path: &str, copy: bool) -> bool {
        let Some(id) = self.document(id) else {
            return false;
        };
        if copy {
            self.app.save_copy(id, Path::new(path));
            return true;
        }
        self.app.save_to(id, PathBuf::from(path))
    }

    fn reload(&mut self, id: BufferId, confirm: bool) -> bool {
        let Some(id) = self.document(id) else {
            return false;
        };
        let dirty = self.app.docs.get(&id).is_some_and(|d| d.doc.is_modified());
        if confirm && dirty {
            self.app.dialogs.changed_files.push(id);
            return false;
        }
        self.app.reload(id, None);
        true
    }

    fn set_language(&mut self, id: BufferId, language: Language) -> bool {
        let Some(id) = self.document(id) else {
            return false;
        };
        let name = language.name().to_lowercase();
        self.app
            .set_language(id, if name == "normal" { "" } else { &name });
        true
    }

    fn set_encoding(&mut self, id: BufferId, wanted: Encoding) -> bool {
        let name = ENCODINGS.iter().find(|e| e.0 == wanted).map(|e| e.1);
        let chosen = name.and_then(encoding::by_id);
        let open = self.document(id).and_then(|id| self.app.docs.get_mut(&id));
        let (Some(chosen), Some(open)) = (chosen, open) else {
            return false;
        };
        open.doc.encoding = chosen;
        open.doc.mark_unsaved();
        true
    }

    fn set_buffer_eol(&mut self, id: BufferId, eol: bytepad_plugin_api::Eol) -> bool {
        let Some(open) = self.document(id).and_then(|id| self.app.docs.get_mut(&id)) else {
            return false;
        };
        open.doc.set_eol(Pane::Main, eol_in(eol));
        true
    }

    fn mark_dirty(&mut self, id: BufferId) {
        if let Some(open) = self.document(id).and_then(|id| self.app.docs.get_mut(&id)) {
            open.doc.mark_unsaved();
        }
    }

    fn rename_untitled(&mut self, id: BufferId, name: &str) -> bool {
        let Some(open) = self.document(id).and_then(|id| self.app.docs.get_mut(&id)) else {
            return false;
        };
        if open.doc.path.is_none() {
            open.doc.title = name.to_owned();
        }
        open.doc.path.is_none()
    }

    fn run_command(&mut self, command: HostCommand) -> bool {
        let Some(command) = translate(command) else {
            return false;
        };
        let ctx = self.app.jobs_ctx();
        self.app.run(&ctx, command);
        true
    }

    fn set_status(&mut self, _: StatusField, text: &str) {
        self.app.toast(Tone::Info, text);
    }

    fn panel_visible(&self, panel: Panel) -> bool {
        match panel {
            Panel::Toolbar => self.app.settings.show_toolbar,
            Panel::StatusBar => self.app.settings.show_status_bar,
            Panel::DocumentList => self.app.is_checked(Action::DocumentList),
            Panel::TabBar | Panel::MenuBar => true,
        }
    }

    fn set_panel_visible(&mut self, panel: Panel, visible: bool) {
        match panel {
            Panel::Toolbar => self.app.settings.show_toolbar = visible,
            Panel::StatusBar => self.app.settings.show_status_bar = visible,
            Panel::DocumentList if self.panel_visible(panel) != visible => {
                self.act(Action::DocumentList)
            }
            _ => {}
        }
    }

    fn find_in_files(&mut self, directory: &str, filter: &str) {
        self.app.find.directory = directory.to_owned();
        self.app.find.filters = filter.to_owned();
        self.app.open_find(crate::ui::dialogs::FindTab::Files);
    }

    fn auto_indent(&self) -> bool {
        self.app.settings.auto_indent
    }

    fn macro_status(&self) -> i64 {
        i64::from(self.app.recorder.active)
    }

    fn take_notifications(&mut self) -> Vec<EditorNotification> {
        self.app.changes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_host_commands_have_an_equivalent() {
        let missing: Vec<_> = HostCommand::NAMED
            .iter()
            .filter(|c| translate(**c).is_none())
            .map(|c| c.name())
            .collect();
        assert!(missing.len() <= 20, "{missing:?}");
    }
}
