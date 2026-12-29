use super::{App, Tone, files::CloseScope, jobs::Purpose, tools};
use crate::{
    command::{Action, Command, MarkAction},
    plugins::Notice,
    settings::{Panel, Step},
    ui::dialogs::Dialog,
};
use bytepad_core::{
    document::{Document, MARK_STYLES},
    edit::CommentAction,
    encoding,
    lines::{CaseOp, LineOp, SortKey},
    search::Query,
    selection::{Selection, Selections},
    text::{self, Eol},
};
use bytepad_i18n::t;
use eframe::egui::{self, ViewportCommand, WindowLevel};
use std::path::{Path, PathBuf};

fn line_op(action: Action) -> Option<LineOp> {
    let sort = |key, descending| Some(LineOp::Sort { key, descending });
    match action {
        Action::RemoveDuplicates => Some(LineOp::RemoveDuplicates),
        Action::RemoveConsecutive => Some(LineOp::RemoveConsecutiveDuplicates),
        Action::RemoveEmpty => Some(LineOp::RemoveEmpty),
        Action::RemoveBlank => Some(LineOp::RemoveBlank),
        Action::ReverseLines => Some(LineOp::Reverse),
        Action::ShuffleLines => Some(LineOp::Shuffle),
        Action::TrimTrailing => Some(LineOp::TrimTrailing),
        Action::TrimLeading => Some(LineOp::TrimLeading),
        Action::TrimBoth => Some(LineOp::TrimBoth),
        Action::EolToSpace => Some(LineOp::JoinWithSpace),
        Action::TrimAndJoin => Some(LineOp::TrimAndJoin),
        Action::TabsToSpaces => Some(LineOp::TabsToSpaces),
        Action::SpacesToTabs => Some(LineOp::SpacesToTabsAll),
        Action::SpacesToTabsLeading => Some(LineOp::SpacesToTabsLeading),
        Action::SortLexAsc => sort(SortKey::Lexicographic, false),
        Action::SortCaseAsc => sort(SortKey::IgnoreCase, false),
        Action::SortLocaleAsc => sort(SortKey::Locale, false),
        Action::SortIntAsc => sort(SortKey::Integer, false),
        Action::SortCommaAsc => sort(SortKey::DecimalComma, false),
        Action::SortDotAsc => sort(SortKey::DecimalDot, false),
        Action::SortLenAsc => sort(SortKey::Length, false),
        Action::SortLexDesc => sort(SortKey::Lexicographic, true),
        Action::SortCaseDesc => sort(SortKey::IgnoreCase, true),
        Action::SortLocaleDesc => sort(SortKey::Locale, true),
        Action::SortIntDesc => sort(SortKey::Integer, true),
        Action::SortCommaDesc => sort(SortKey::DecimalComma, true),
        Action::SortDotDesc => sort(SortKey::DecimalDot, true),
        Action::SortLenDesc => sort(SortKey::Length, true),
        _ => None,
    }
}

fn case_op(action: Action) -> Option<CaseOp> {
    Some(match action {
        Action::CaseUpper => CaseOp::Upper,
        Action::CaseLower => CaseOp::Lower,
        Action::CaseProper => CaseOp::Proper,
        Action::CaseProperBlend => CaseOp::ProperBlend,
        Action::CaseSentence => CaseOp::Sentence,
        Action::CaseSentenceBlend => CaseOp::SentenceBlend,
        Action::CaseInvert => CaseOp::Invert,
        Action::CaseRandom => CaseOp::Random,
        _ => return None,
    })
}

type TextTool = fn(&str) -> Result<String, String>;

fn text_tool(action: Action) -> Option<TextTool> {
    Some(match action {
        Action::Base64Encode => |s| Ok(tools::base64_encode(s.as_bytes())),
        Action::Base64Decode => tools::base64_decode_text,
        Action::UrlEncode => |s| Ok(tools::url_encode(s)),
        Action::UrlDecode => tools::url_decode,
        Action::JsonFormat => |s| tools::json(s, true),
        Action::JsonMinify => |s| tools::json(s, false),
        _ => return None,
    })
}

impl App {
    pub fn is_checked(&self, action: Action) -> bool {
        let s = &self.settings;
        match action {
            Action::ShowSpaces => s.show_spaces,
            Action::ShowEol => s.show_eol,
            Action::ShowControl => s.show_control,
            Action::ShowIndentGuides => s.show_guides,
            Action::ShowWrapSymbol => s.show_wrap_symbol,
            Action::WordWrap => s.word_wrap,
            Action::AlwaysOnTop => s.always_on_top,
            Action::DistractionFree => self.distraction_free,
            Action::DocumentMap => s.document_map,
            Action::WorkspacePanel => s.panel == Some(Panel::Workspace),
            Action::ProjectPanel => s.panel == Some(Panel::Project),
            Action::DocumentList => s.panel == Some(Panel::DocumentList),
            Action::FunctionList => s.panel == Some(Panel::FunctionList),
            Action::ClipboardPanel => s.panel == Some(Panel::Clipboard),
            Action::CharacterPanel => s.panel == Some(Panel::Characters),
            Action::ResultsPanel => self.results.visible,
            Action::SyncVertical => s.sync_vertical,
            Action::SyncHorizontal => s.sync_horizontal,
            Action::ToggleToolbar => s.show_toolbar,
            Action::ToggleStatusBar => s.show_status_bar,
            Action::MacroRecord => self.recorder.active,
            Action::Monitor => self.current().is_some_and(|d| d.doc.monitoring),
            Action::ReadOnly => self.current().is_some_and(|d| d.doc.user_read_only),
            Action::FileReadOnly => self.current().is_some_and(|d| d.doc.file_read_only),
            Action::PinTab => self.current().is_some_and(|d| d.doc.pinned),
            Action::BeginEndSelect => self.begin_select.is_some(),
            Action::EolCrlf => self.current().is_some_and(|d| d.doc.eol == Eol::Crlf),
            Action::EolLf => self.current().is_some_and(|d| d.doc.eol == Eol::Lf),
            Action::EolCr => self.current().is_some_and(|d| d.doc.eol == Eol::Cr),
            _ => false,
        }
    }

    pub fn is_enabled(&self, action: Action) -> bool {
        let Some(open) = self.current() else {
            return true;
        };
        let doc = &open.doc;
        let saved = doc.path.is_some();
        match action {
            Action::Undo => doc.can_undo(),
            Action::Redo => doc.can_redo(),
            Action::Reload
            | Action::OpenContaining
            | Action::OpenTerminal
            | Action::OpenDefault
            | Action::Trash
            | Action::Monitor
            | Action::FileReadOnly
            | Action::CopyPath
            | Action::CopyDir
            | Action::MoveToInstance
            | Action::OpenInInstance => saved,
            Action::MacroPlay | Action::MacroSave => {
                !self.recorder.active && !self.recorder.steps.is_empty()
            }
            Action::RestoreClosed | Action::OpenAllRecent | Action::ClearRecent => {
                !self.recent.is_empty()
            }
            Action::FocusOther => self.is_split(),
            _ => true,
        }
    }

    fn records(action: Action) -> bool {
        use crate::command::Group;
        matches!(action.group(), Group::Edit | Group::Search | Group::Tools)
            && !matches!(
                action,
                Action::Find
                    | Action::Replace
                    | Action::FindInFiles
                    | Action::GoTo
                    | Action::MarkDialog
                    | Action::ColumnEditor
                    | Action::FindCharacters
                    | Action::IncrementalSearch
                    | Action::ClipboardPanel
                    | Action::CharacterPanel
                    | Action::ResultsPanel
                    | Action::FindNext
                    | Action::FindPrevious
            )
    }

    pub fn run(&mut self, ctx: &egui::Context, command: Command) {
        let recordable = match &command {
            Command::Action(action) => Self::records(*action),
            Command::Mark(..) | Command::FoldLevel(_) | Command::UnfoldLevel(_) => true,
            _ => false,
        };
        if self.recorder.active && recordable {
            self.recorder.steps.push(Step::Command(command.clone()));
        }
        match command {
            Command::Action(action) => {
                if self.is_enabled(action) {
                    self.act(ctx, action);
                }
            }
            Command::Mark(action, style) => {
                self.mark(action, usize::from(style).min(MARK_STYLES - 1))
            }
            Command::FoldLevel(level) => self.fold_all(Some(level.into()), true),
            Command::UnfoldLevel(level) => self.fold_all(Some(level.into()), false),
            Command::TabColor(color) => {
                if let Some(open) = self.current_mut() {
                    open.doc.color = (color > 0).then_some(color - 1);
                }
            }
            Command::SelectTab(n) => {
                let last = self.pane().tabs.len().saturating_sub(1);
                let index = if n == 9 { last } else { usize::from(n) - 1 };
                self.activate(self.focused, index);
            }
            Command::SetLanguage(id) => {
                if let Some(current) = self.current_id() {
                    self.set_language(current, &id);
                }
            }
            Command::SetEncoding(id) => self.reinterpret(&id),
            Command::ConvertEncoding(id) => {
                if let (Some(encoding), Some(open)) = (encoding::by_id(&id), self.current_mut())
                    && open.doc.encoding != encoding
                    && !open.doc.is_read_only()
                {
                    open.doc.encoding = encoding;
                    open.doc.mark_unsaved();
                }
            }
            Command::SetLocale(code) => {
                bytepad_i18n::select(&code);
                self.settings.locale = Some(code);
            }
            Command::SetTheme(id) => {
                let dark = crate::ui::theme::list()
                    .find(|t| t.0 == id)
                    .is_some_and(|t| t.2);
                if dark {
                    self.settings.dark_theme = id.clone();
                } else {
                    self.settings.light_theme = id.clone();
                }
                self.settings.theme = id;
                self.apply_appearance(ctx);
                self.notify(Notice::Theme(self.theme.dark));
            }
            Command::OpenPath(path) => {
                self.open_path(&path);
            }
            Command::RunMacro(name) => {
                if let Some(steps) = self.automation.macros.get(&name).map(|m| m.steps.clone()) {
                    self.play(ctx, &steps, 1);
                }
            }
            Command::RunSaved(name) => {
                if let Some(command) = self.automation.runs.get(&name).map(|r| r.command.clone()) {
                    self.launch(&command);
                }
            }
            Command::Plugin(id) => {
                if let Some(plugins) = &mut self.plugins {
                    plugins.run(id);
                }
            }
        }
        ctx.request_repaint();
    }

    fn reinterpret(&mut self, id: &str) {
        let Some(encoding) = encoding::by_id(id) else {
            return;
        };
        let Some(open) = self.current_mut() else {
            return;
        };
        if open.doc.path.is_none() || open.doc.is_empty() {
            open.doc.encoding = encoding;
            return;
        }
        if open.doc.is_modified() {
            self.toast(Tone::Error, t!("error.reinterpret"));
            return;
        }
        let id = open.doc.id();
        self.reload(id, Some(encoding));
    }

    fn fold_all(&mut self, level: Option<usize>, fold: bool) {
        let pane = self.focused;
        if let Some(open) = self.current_mut() {
            open.fold_all(pane, level, fold);
        }
    }

    fn mark(&mut self, action: MarkAction, style: usize) {
        let pane = self.focused;
        let word_chars = self.settings.word_chars.clone();
        let Some(open) = self.current_mut() else {
            return;
        };
        let doc = &mut open.doc;
        match action {
            MarkAction::All => {
                let Some(range) = doc.word_under_caret(pane, &word_chars) else {
                    return;
                };
                let whole = doc.selections(pane).is_empty();
                if let Ok(matcher) = Query::literal(doc.slice(range), true, whole).compile() {
                    let content = doc.text().into_owned();
                    let ranges: Vec<_> = matcher
                        .iter(&content, 0..content.len())
                        .map(|r| doc.rope().byte_to_char(r.start)..doc.rope().byte_to_char(r.end))
                        .collect();
                    doc.add_marks(style, ranges);
                }
            }
            MarkAction::One => {
                if let Some(range) = doc.word_under_caret(pane, &word_chars) {
                    doc.add_marks(style, [range]);
                }
            }
            MarkAction::Clear => doc.clear_marks(Some(style)),
            MarkAction::Next | MarkAction::Previous => {
                let head = doc.selections(pane).primary().start();
                let marks = doc.marks(style);
                let target = if action == MarkAction::Next {
                    marks.iter().find(|m| m.start > head).or(marks.first())
                } else {
                    marks.iter().rev().find(|m| m.start < head).or(marks.last())
                };
                if let Some(mark) = target.cloned() {
                    self.edit(|doc, pane| doc.select(pane, mark.start, mark.end));
                }
            }
            MarkAction::Copy => {
                let lines: Vec<_> = doc
                    .marks(style)
                    .iter()
                    .map(|m| doc.slice(m.clone()))
                    .collect();
                self.copy_text(lines.join("\n"));
            }
        }
    }

    pub fn copy_text(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        self.jobs_ctx().copy_text(text.clone());
        self.clipboard.retain(|c| *c != text);
        self.clipboard.push_front(text);
        self.clipboard.truncate(50);
    }

    fn selection_or_line(&self) -> Option<String> {
        let open = self.current()?;
        let selected = open.doc.selected_text(self.focused);
        if selected.is_empty() {
            Some(
                open.doc
                    .lines_text(open.doc.selected_line_range(self.focused)),
            )
        } else {
            Some(selected)
        }
    }

    pub fn act(&mut self, ctx: &egui::Context, action: Action) {
        let word_chars = self.settings.word_chars.clone();
        if let Some(op) = line_op(action) {
            let width = self.indent().width;
            self.edit(|doc, pane| doc.transform_lines(pane, op, width));
            return;
        }
        if let Some(op) = case_op(action) {
            self.edit(|doc, pane| doc.change_case(pane, op, &word_chars));
            return;
        }
        if let Some(tool) = text_tool(action) {
            self.transform_selection(tool);
            return;
        }
        let id = self.current_id();
        match action {
            Action::New => {
                self.new_document();
            }
            Action::Open => self.jobs.pick(Purpose::Open, self.directory(), None),
            Action::OpenFolder => self.jobs.pick(Purpose::OpenFolder, self.directory(), None),
            Action::OpenContaining => self.open_external(|path| Some(path.parent()?.to_owned())),
            Action::OpenDefault => self.open_external(|path| Some(path.to_owned())),
            Action::OpenTerminal => {
                if let Some(directory) = self.directory()
                    && let Err(error) = crate::platform::open_terminal(&directory)
                {
                    self.toast(Tone::Error, error.to_string());
                }
            }
            Action::Reload => match id {
                Some(id) if self.current().is_some_and(|d| d.doc.is_modified()) => {
                    self.dialogs.changed_files.push(id);
                }
                Some(id) => self.reload(id, None),
                None => {}
            },
            Action::Save => {
                if let Some(id) = id {
                    self.save(id);
                }
            }
            Action::SaveAs => {
                if let Some(id) = id {
                    self.save_as(id);
                }
            }
            Action::SaveCopy => {
                if let Some(id) = id {
                    let name = self.current().map(|d| d.doc.title.clone());
                    self.jobs
                        .pick(Purpose::SaveCopy(id), self.directory(), name);
                }
            }
            Action::SaveAll => {
                if self.settings.confirm_save_all {
                    self.dialogs.open(Dialog::ConfirmSaveAll);
                } else {
                    self.save_all();
                }
            }
            Action::Rename => self.dialogs.open_rename(
                self.docs
                    .get(&id.unwrap_or(bytepad_core::document::DocumentId(0)))
                    .map(|d| d.doc.title.clone()),
            ),
            Action::Close => self.close_tab(self.focused, self.pane().active),
            Action::CloseAll => self.close_scope(CloseScope::All),
            Action::CloseOthers => self.close_scope(CloseScope::Others),
            Action::CloseUnpinned => self.close_scope(CloseScope::Unpinned),
            Action::CloseLeft => self.close_scope(CloseScope::Left),
            Action::CloseRight => self.close_scope(CloseScope::Right),
            Action::CloseUnchanged => self.close_scope(CloseScope::Unchanged),
            Action::Trash => self.dialogs.open(Dialog::ConfirmTrash),
            Action::LoadSession => self.jobs.pick(Purpose::LoadSession, self.directory(), None),
            Action::SaveSession => {
                self.jobs.pick(
                    Purpose::SaveSession,
                    self.directory(),
                    Some("session.json".into()),
                );
            }
            Action::Print => self.print(),
            Action::ExportHtml => self.export_dialog(Purpose::ExportHtml, "html"),
            Action::ExportRtf => self.export_dialog(Purpose::ExportRtf, "rtf"),
            Action::RestoreClosed => {
                let closed = self
                    .recent
                    .iter()
                    .find(|p| self.find_open(p).is_none())
                    .cloned();
                if let Some(path) = closed {
                    self.open_path(&path);
                }
            }
            Action::OpenAllRecent => {
                for path in self.recent.clone() {
                    self.open_path(&path);
                }
            }
            Action::ClearRecent => self.recent.clear(),
            Action::Exit => self.request_exit(),
            Action::Undo => {
                self.edit(|doc, pane| doc.undo(pane));
            }
            Action::Redo => {
                self.edit(|doc, pane| doc.redo(pane));
            }
            Action::Copy | Action::CopyLine => {
                if let Some(text) = self.selection_or_line() {
                    self.copy_text(text);
                }
            }
            Action::Cut | Action::CutLine => {
                let Some(text) = self.selection_or_line() else {
                    return;
                };
                if self.current().is_some_and(|d| d.doc.is_read_only()) {
                    self.toast(Tone::Info, t!("toast.read_only"));
                    return;
                }
                self.copy_text(text);
                self.edit(|doc, pane| {
                    if doc.selections(pane).is_empty() || action == Action::CutLine {
                        doc.delete_lines(pane)
                    } else {
                        doc.delete_selection(pane)
                    }
                });
            }
            Action::Paste => {
                if let Some(text) = crate::platform::clipboard_text() {
                    self.edit(|doc, pane| doc.paste(pane, &text));
                }
            }
            Action::Delete => {
                self.edit(|doc, pane| doc.delete(pane, bytepad_core::edit::Deletion::Forward, ""));
            }
            Action::SelectAll => {
                if let Some(open) = self.current_mut() {
                    let len = open.doc.len();
                    let pane = self.focused;
                    if let Some(open) = self.current_mut() {
                        open.doc.select(pane, 0, len);
                    }
                }
            }
            Action::BeginEndSelect => {
                let head = self
                    .current()
                    .map(|d| d.doc.selections(self.focused).primary().head);
                match self.begin_select.take() {
                    None => self.begin_select = head,
                    Some(start) => {
                        self.edit(|doc, pane| doc.select(pane, start, head.unwrap_or(start)));
                    }
                }
            }
            Action::InsertDateShort | Action::InsertDateLong => {
                let format = if action == Action::InsertDateShort {
                    self.settings.date_format.clone()
                } else {
                    "%A, %d %B %Y %H:%M:%S".into()
                };
                match jiff::fmt::strtime::format(&format, &jiff::Zoned::now()) {
                    Ok(date) => {
                        self.edit(|doc, pane| doc.paste(pane, &date));
                    }
                    Err(error) => self.toast(Tone::Error, error.to_string()),
                }
            }
            Action::CopyPath | Action::CopyName | Action::CopyDir => {
                let Some(open) = self.current() else { return };
                let path = open.doc.path.clone();
                let text = match action {
                    Action::CopyName => open.doc.title.clone(),
                    Action::CopyPath => path.map(|p| p.display().to_string()).unwrap_or_default(),
                    _ => path
                        .as_deref()
                        .and_then(Path::parent)
                        .map(|p| p.display().to_string())
                        .unwrap_or_default(),
                };
                self.copy_text(text);
            }
            Action::CopyAllNames | Action::CopyAllPaths => {
                let tabs = self.panes.iter().flat_map(|p| &p.tabs);
                let lines: Vec<String> = tabs
                    .filter_map(|id| self.docs.get(id))
                    .filter_map(|d| {
                        if action == Action::CopyAllNames {
                            Some(d.doc.title.clone())
                        } else {
                            d.doc.path.as_ref().map(|p| p.display().to_string())
                        }
                    })
                    .collect();
                self.copy_text(lines.join("\n"));
            }
            Action::IndentMore | Action::IndentLess => {
                let indent = self.indent();
                self.edit(|doc, pane| doc.shift_lines(pane, indent, action == Action::IndentMore));
            }
            Action::DuplicateLine => {
                self.edit(Document::duplicate);
            }
            Action::DeleteLine => {
                self.edit(Document::delete_lines);
            }
            Action::SplitLines => {
                let columns = match self.settings.edge_column {
                    0 => 80,
                    n => n,
                };
                self.edit(|doc, pane| doc.split_lines(pane, columns));
            }
            Action::JoinLines => {
                self.edit(Document::join_lines);
            }
            Action::MoveLineUp | Action::MoveLineDown => {
                self.edit(|doc, pane| doc.move_lines(pane, action == Action::MoveLineDown));
            }
            Action::InsertAbove | Action::InsertBelow => {
                self.edit(|doc, pane| doc.insert_blank_line(pane, action == Action::InsertBelow));
            }
            Action::CommentToggle => self.comment(CommentAction::Toggle),
            Action::CommentAdd => self.comment(CommentAction::Add),
            Action::CommentRemove => self.comment(CommentAction::Remove),
            Action::BlockComment | Action::BlockUncomment => {
                let block = self.current().and_then(|d| d.language()).and_then(|l| {
                    l.definition()
                        .block_comments
                        .iter()
                        .find(|b| !b.pattern)
                        .cloned()
                });
                match block {
                    Some(block) => {
                        let add = action == Action::BlockComment;
                        self.edit(|doc, pane| {
                            doc.comment_block(pane, &block.open, &block.close, add)
                        });
                    }
                    None => self.toast(Tone::Info, t!("toast.no_comments")),
                }
            }
            Action::CompleteFunction => self.complete(super::completion::Source::Functions),
            Action::CompleteWord => self.complete(super::completion::Source::Words),
            Action::CompletePath => self.complete(super::completion::Source::Paths),
            Action::ParameterHint => self.show_hint(),
            Action::EolCrlf => self.set_eol(Eol::Crlf),
            Action::EolLf => self.set_eol(Eol::Lf),
            Action::EolCr => self.set_eol(Eol::Cr),
            Action::PasteHtml => {
                if let Some(html) = crate::platform::clipboard_html() {
                    self.edit(|doc, pane| doc.paste(pane, &html));
                }
            }
            Action::CopyBinary => {
                if let Some(open) = self.current() {
                    let selected = open.doc.selected_text(self.focused);
                    self.copy_text(tools::to_hex(&open.doc.encoding.encode_lossy(&selected).0));
                }
            }
            Action::PasteBinary => {
                let bytes = crate::platform::clipboard_text().and_then(|t| tools::from_hex(&t));
                match bytes {
                    Some(bytes) => {
                        self.edit(|doc, pane| {
                            let decoded = doc.encoding.decode(&bytes).into_owned();
                            doc.paste(pane, &decoded)
                        });
                    }
                    None => self.toast(Tone::Error, t!("error.hex")),
                }
            }
            Action::OpenSelection => self.open_selection(),
            Action::SearchWeb => {
                let Some(open) = self.current() else { return };
                let Some(range) = open.doc.word_under_caret(self.focused, &word_chars) else {
                    return;
                };
                let query = tools::url_encode(&open.doc.slice(range));
                let url = self.settings.search_url.replace("{query}", &query);
                ctx.open_url(egui::OpenUrl::new_tab(url));
            }
            Action::Redact => self.transform_selection(|s| {
                Ok(s.chars()
                    .map(|c| if c.is_whitespace() { c } else { '█' })
                    .collect())
            }),
            Action::MultiSelectAll => self.select_occurrences(),
            Action::MultiSelectNext => self.add_occurrence(false),
            Action::MultiSelectSkip => self.add_occurrence(true),
            Action::MultiSelectUndo => {
                if let Some(previous) = self.added_carets.pop() {
                    self.edit(|doc, pane| doc.set_selections(pane, previous));
                }
            }
            Action::ReadOnly => {
                if let Some(open) = self.current_mut() {
                    open.doc.user_read_only = !open.doc.user_read_only;
                }
            }
            Action::ReadOnlyAll | Action::ReadOnlyNone => {
                for open in self.docs.values_mut() {
                    open.doc.user_read_only = action == Action::ReadOnlyAll;
                }
            }
            Action::FileReadOnly => self.toggle_file_read_only(),
            Action::Find => self.open_find(crate::ui::dialogs::FindTab::Find),
            Action::Replace => self.open_find(crate::ui::dialogs::FindTab::Replace),
            Action::FindInFiles => self.open_find(crate::ui::dialogs::FindTab::Files),
            Action::MarkDialog => self.open_find(crate::ui::dialogs::FindTab::Mark),
            Action::FindNext => {
                self.find_step(true);
            }
            Action::FindPrevious => {
                self.find_step(false);
            }
            Action::SelectFindNext | Action::SelectFindPrevious => {
                let Some(open) = self.current() else { return };
                let Some(range) = open.doc.word_under_caret(self.focused, &word_chars) else {
                    return;
                };
                let query = Query::literal(open.doc.slice(range), false, false);
                self.find.set_query(query);
                self.find_step(action == Action::SelectFindNext);
            }
            Action::IncrementalSearch => {
                self.find.incremental = !self.find.incremental;
                self.find.focus = true;
                if !self.find.incremental {
                    self.focus_editor = true;
                }
            }
            Action::ResultsPanel => self.results.visible = !self.results.visible,
            Action::NextResult => self.step_result(true),
            Action::PreviousResult => self.step_result(false),
            Action::GoToBrace | Action::SelectBrace => {
                self.edit(|doc, pane| {
                    let head = doc.selections(pane).primary().head;
                    if let Some((from, to)) = text::matching_bracket(doc.rope(), head) {
                        if action == Action::GoToBrace {
                            doc.set_caret(pane, to);
                        } else {
                            doc.select(pane, from.min(to) + 1, from.max(to));
                        }
                    }
                });
            }
            Action::NextChange | Action::PreviousChange => {
                self.jump(action == Action::NextChange, Document::changed_lines);
            }
            Action::ClearChanges => {
                if let Some(open) = self.current_mut() {
                    open.doc.clear_change_history();
                }
            }
            Action::ClearMarks => {
                if let Some(open) = self.current_mut() {
                    open.doc.clear_marks(None);
                }
            }
            Action::CopyMarked => {
                let Some(open) = self.current() else { return };
                let mut marks: Vec<_> = (0..MARK_STYLES)
                    .flat_map(|s| open.doc.marks(s).iter().cloned())
                    .collect();
                marks.sort_by_key(|m| m.start);
                let lines: Vec<_> = marks.into_iter().map(|m| open.doc.slice(m)).collect();
                self.copy_text(lines.join("\n"));
            }
            Action::ToggleBookmark => {
                let pane = self.focused;
                if let Some(open) = self.current_mut() {
                    let line = open.doc.caret_line(pane);
                    open.doc.toggle_bookmark(line);
                }
            }
            Action::NextBookmark | Action::PreviousBookmark => {
                self.jump(action == Action::NextBookmark, |doc| {
                    doc.bookmarked_lines().collect()
                });
            }
            Action::ClearBookmarks => {
                if let Some(open) = self.current_mut() {
                    open.doc.clear_bookmarks();
                }
            }
            Action::InvertBookmarks => {
                if let Some(open) = self.current_mut() {
                    open.doc.invert_bookmarks();
                }
            }
            Action::CopyBookmarked | Action::CutBookmarked => {
                let Some(open) = self.current() else { return };
                let copied = open.doc.lines_text(open.doc.bookmarked_lines());
                self.copy_text(copied);
                if action == Action::CutBookmarked {
                    self.act(ctx, Action::RemoveBookmarked);
                }
            }
            Action::PasteBookmarked => {
                if let Some(text) = crate::platform::clipboard_text() {
                    let text = text.trim_end_matches(['\r', '\n']).to_owned();
                    self.edit(|doc, pane| {
                        let lines: Vec<usize> = doc.bookmarked_lines().collect();
                        doc.replace_lines(pane, &lines, &text)
                    });
                }
            }
            Action::RemoveBookmarked | Action::RemoveUnbookmarked => {
                self.edit(|doc, pane| {
                    let marked = action == Action::RemoveBookmarked;
                    let lines: Vec<usize> = (0..doc.rope().len_lines())
                        .filter(|line| doc.is_bookmarked(*line) == marked)
                        .collect();
                    doc.remove_lines(pane, lines)
                });
            }
            Action::GoTo => self.dialogs.open(Dialog::GoTo),
            Action::ColumnEditor => self.dialogs.open(Dialog::ColumnEditor),
            Action::FindCharacters => self.dialogs.open(Dialog::FindCharacters),
            Action::CommandPalette => self.dialogs.open(Dialog::Palette),
            Action::Summary => self.dialogs.open(Dialog::Summary),
            Action::DefineLanguage => self.dialogs.open(Dialog::Languages),
            Action::Preferences => self.dialogs.open(Dialog::Preferences),
            Action::StyleConfigurator => self.dialogs.open(Dialog::Styles),
            Action::ShortcutMapper => self.dialogs.open(Dialog::Shortcuts),
            Action::MacroSave => self.dialogs.open(Dialog::SaveMacro),
            Action::MacroRepeat => self.dialogs.open(Dialog::RepeatMacro),
            Action::Run => self.dialogs.open(Dialog::Run),
            Action::PluginManager => self.dialogs.open(Dialog::Plugins),
            Action::CommandLineHelp => self.dialogs.open(Dialog::CommandLine),
            Action::DebugInfo => self.dialogs.open(Dialog::DebugInfo),
            Action::About => self.dialogs.open(Dialog::About),
            Action::CharacterPanel => self.toggle_panel(Panel::Characters),
            Action::ClipboardPanel => self.toggle_panel(Panel::Clipboard),
            Action::WorkspacePanel => self.toggle_panel(Panel::Workspace),
            Action::ProjectPanel => self.toggle_panel(Panel::Project),
            Action::DocumentList => self.toggle_panel(Panel::DocumentList),
            Action::FunctionList => self.toggle_panel(Panel::FunctionList),
            Action::DocumentMap => self.settings.document_map ^= true,
            Action::AlwaysOnTop => {
                self.settings.always_on_top ^= true;
                let level = if self.settings.always_on_top {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                };
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
            }
            Action::FullScreen => {
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!full));
            }
            Action::DistractionFree => {
                self.distraction_free = !self.distraction_free;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.distraction_free));
            }
            Action::ShowSpaces => self.settings.show_spaces ^= true,
            Action::ShowEol => self.settings.show_eol ^= true,
            Action::ShowControl => self.settings.show_control ^= true,
            Action::ShowIndentGuides => self.settings.show_guides ^= true,
            Action::ShowWrapSymbol => self.settings.show_wrap_symbol ^= true,
            Action::WordWrap => {
                self.settings.word_wrap ^= true;
                self.pane_mut().view.reveal();
            }
            Action::SyncVertical => self.settings.sync_vertical ^= true,
            Action::SyncHorizontal => self.settings.sync_horizontal ^= true,
            Action::ToggleToolbar => self.settings.show_toolbar ^= true,
            Action::ToggleStatusBar => self.settings.show_status_bar ^= true,
            Action::SplitOrientation => self.settings.split_vertical ^= true,
            Action::ZoomIn => self.settings.zoom = (self.settings.zoom + 1).min(40),
            Action::ZoomOut => self.settings.zoom = (self.settings.zoom - 1).max(-10),
            Action::ZoomReset => self.settings.zoom = 0,
            Action::MoveToOther => self.move_to_other(false),
            Action::CloneToOther => self.move_to_other(true),
            Action::MoveToInstance | Action::OpenInInstance => {
                self.open_elsewhere(action == Action::MoveToInstance)
            }
            Action::FirstTab => self.activate(self.focused, 0),
            Action::LastTab => {
                self.activate(self.focused, self.pane().tabs.len().saturating_sub(1))
            }
            Action::NextTab | Action::PreviousTab => {
                let count = self.pane().tabs.len();
                if count > 0 {
                    let step = if action == Action::NextTab {
                        1
                    } else {
                        count - 1
                    };
                    self.activate(self.focused, (self.pane().active + step) % count);
                }
            }
            Action::MoveTabForward | Action::MoveTabBackward => {
                let (pane, index) = (self.focused, self.pane().active);
                let target = if action == Action::MoveTabForward {
                    index + 1
                } else {
                    index.saturating_sub(1)
                };
                self.move_tab((pane, index), (pane, target));
            }
            Action::PinTab => {
                if let Some(open) = self.current_mut() {
                    open.doc.pinned = !open.doc.pinned;
                }
            }
            Action::FocusOther => {
                let other = self.focused.other();
                if self.is_split() {
                    self.activate(other, self.panes[other as usize].active);
                }
            }
            Action::HideLines => {
                self.edit(|doc, pane| {
                    let lines = doc.selected_line_range(pane);
                    let range = (
                        text::line_start(doc.rope(), lines.start),
                        text::line_start(doc.rope(), lines.end),
                    );
                    if lines.len() < doc.rope().len_lines() {
                        doc.view_mut(pane).hidden.push(range);
                        let next = if lines.end < doc.rope().len_lines() {
                            lines.end
                        } else {
                            lines.start - 1
                        };
                        doc.set_caret(pane, text::line_start(doc.rope(), next));
                    }
                });
            }
            Action::ShowHiddenLines => {
                self.edit(|doc, pane| doc.view_mut(pane).hidden.clear());
            }
            Action::FoldAll => self.fold_all(None, true),
            Action::UnfoldAll => self.fold_all(None, false),
            Action::FoldCurrent | Action::UnfoldCurrent => {
                let pane = self.focused;
                if let Some(open) = self.current_mut() {
                    let line = open.doc.caret_line(pane);
                    if let Some(header) = open.syntax.enclosing_header(open.doc.rope(), line) {
                        open.set_fold(pane, header, action == Action::FoldCurrent);
                    }
                }
            }
            Action::Monitor => {
                if let Some(open) = self.current_mut() {
                    open.doc.monitoring = !open.doc.monitoring;
                }
            }
            Action::ImportLanguage => self.jobs.pick(Purpose::ImportLanguage, None, None),
            Action::ToggleTheme => {
                let next = if self.theme.dark {
                    self.settings.light_theme.clone()
                } else {
                    self.settings.dark_theme.clone()
                };
                self.run(ctx, Command::SetTheme(next));
            }
            Action::HashMd5 => self.copy_hash(tools::md5),
            Action::HashSha1 => self.copy_hash(tools::sha1),
            Action::HashSha256 => self.copy_hash(tools::sha256),
            Action::HashSha512 => self.copy_hash(tools::sha512),
            Action::MacroRecord => self.toggle_recording(),
            Action::MacroPlay => {
                let steps = self.recorder.steps.clone();
                self.play(ctx, &steps, 1);
            }
            Action::OpenPluginsFolder => {
                let folder = self.paths.plugins();
                let opened =
                    std::fs::create_dir_all(&folder).and_then(|()| open::that_detached(&folder));
                if let Err(error) = opened {
                    self.toast(Tone::Error, error.to_string());
                }
            }
            _ => {}
        }
    }

    fn set_eol(&mut self, eol: Eol) {
        self.edit(|doc, pane| {
            if !doc.is_read_only() {
                doc.set_eol(pane, eol);
            }
        });
    }

    fn comment(&mut self, action: CommentAction) {
        let marker = self
            .current()
            .and_then(|d| d.language())
            .and_then(|l| l.definition().line_comments.first().cloned());
        match marker {
            Some(marker) => {
                self.edit(|doc, pane| doc.comment_lines(pane, &marker, action));
            }
            None => {
                let next = if action == CommentAction::Remove {
                    Action::BlockUncomment
                } else {
                    Action::BlockComment
                };
                let ctx = self.jobs_ctx();
                self.act(&ctx, next);
            }
        }
    }

    pub fn jobs_ctx(&self) -> egui::Context {
        self.jobs.ctx().clone()
    }

    fn transform_selection(&mut self, f: impl Fn(&str) -> Result<String, String>) {
        let pane = self.focused;
        let Some(open) = self.current() else { return };
        let doc = &open.doc;
        let mut targets: Vec<Selection> = doc
            .selections(pane)
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect();
        if targets.is_empty() {
            targets.push(Selection::new(0, doc.len()));
        }
        let results: Result<Vec<_>, String> = targets
            .iter()
            .map(|s| f(&doc.slice(s.range())).map(|new| (s.start(), s.end(), new)))
            .collect();
        match results {
            Ok(edits) => {
                self.edit(|doc, pane| {
                    let tx = bytepad_core::transaction::Transaction::replace_all(doc.rope(), edits);
                    let after = Selections::from_ranges(targets, 0).transform(|s| {
                        use bytepad_core::transaction::Bias;
                        Selection::new(
                            tx.map(s.start(), Bias::Before),
                            tx.map(s.end(), Bias::After),
                        )
                    });
                    doc.apply(
                        pane,
                        tx,
                        Some(after),
                        bytepad_core::history::EditKind::Other,
                    )
                });
            }
            Err(error) => self.toast(Tone::Error, error),
        }
    }

    fn copy_hash(&mut self, hash: fn(&[u8]) -> String) {
        let Some(open) = self.current() else { return };
        let selected = open.doc.selected_text(self.focused);
        let bytes = if selected.is_empty() {
            open.doc.encode_lossy()
        } else {
            open.doc.encoding.encode_lossy(&selected).0
        };
        let digest = hash(&bytes);
        self.copy_text(digest.clone());
        self.toast(Tone::Success, digest);
    }

    fn open_external(&mut self, target: impl Fn(&Path) -> Option<PathBuf>) {
        let path = self.current().and_then(|d| d.doc.path.clone());
        if let Some(target) = path.as_deref().and_then(target)
            && let Err(error) = open::that_detached(target)
        {
            self.toast(Tone::Error, error.to_string());
        }
    }

    fn open_selection(&mut self) {
        let Some(open) = self.current() else { return };
        let selected = open.doc.selected_text(self.focused);
        let name = if selected.trim().is_empty() {
            let line = open.doc.caret_line(self.focused);
            text::line_text(open.doc.rope(), line)
        } else {
            selected
        };
        let name = name.trim().trim_matches(['"', '\'', '<', '>']).to_owned();
        let mut path = PathBuf::from(&name);
        if path.is_relative()
            && let Some(directory) = self.directory()
        {
            path = directory.join(path);
        }
        if path.is_dir() {
            self.add_folder(path);
        } else {
            self.open_path(&path);
        }
    }

    fn open_elsewhere(&mut self, close: bool) {
        let Some(open) = self.current() else { return };
        if close && open.doc.is_modified() {
            self.toast(Tone::Error, t!("error.unsaved_move"));
            return;
        }
        let Some(path) = open.doc.path.clone() else {
            return;
        };
        let id = open.doc.id();
        let started = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .arg("--new-window")
                .arg(path)
                .spawn()
        });
        match started {
            Ok(_) if close => self.remove_document(id),
            Ok(_) => {}
            Err(error) => self.toast(Tone::Error, error.to_string()),
        }
    }

    fn toggle_file_read_only(&mut self) {
        let Some(open) = self.current() else { return };
        let Some(path) = open.doc.path.clone() else {
            return;
        };
        let read_only = !open.doc.file_read_only;
        match crate::platform::set_read_only(&path, read_only) {
            Ok(()) => {
                if let Some(open) = self.current_mut() {
                    open.doc.file_read_only = read_only;
                }
            }
            Err(error) => self.toast(Tone::Error, error.to_string()),
        }
    }

    fn jump(&mut self, forward: bool, lines: impl Fn(&Document) -> Vec<usize>) {
        self.edit(|doc, pane| {
            let from = doc.caret_line(pane);
            if let Some(line) = Document::adjacent_line(lines(doc).into_iter(), from, forward) {
                doc.set_caret(pane, text::line_start(doc.rope(), line));
            }
        });
    }

    fn occurrence_query(&self) -> Option<(Query, Option<Selection>)> {
        let open = self.current()?;
        let pane = self.focused;
        let range = open.doc.word_under_caret(pane, &self.settings.word_chars)?;
        let whole = open.doc.selections(pane).primary().is_empty();
        let query = Query::literal(open.doc.slice(range.clone()), true, whole);
        Some((query, whole.then(|| Selection::new(range.start, range.end))))
    }

    fn select_occurrences(&mut self) {
        let Some((query, _)) = self.occurrence_query() else {
            return;
        };
        self.edit(|doc, pane| {
            let content = doc.text().into_owned();
            if let Ok(matcher) = query.compile() {
                let rope = doc.rope();
                let ranges: Vec<_> = matcher
                    .iter(&content, 0..content.len())
                    .take(20_000)
                    .map(|r| Selection::new(rope.byte_to_char(r.start), rope.byte_to_char(r.end)))
                    .collect();
                if !ranges.is_empty() {
                    doc.set_selections(pane, Selections::from_ranges(ranges, 0));
                }
            }
        });
    }

    fn add_occurrence(&mut self, skip: bool) {
        let Some((query, word)) = self.occurrence_query() else {
            return;
        };
        let before = self
            .current()
            .map(|d| d.doc.selections(self.focused).clone());
        self.edit(|doc, pane| {
            if let Some(word) = word {
                doc.set_selections(pane, Selections::single(word));
                return;
            }
            let Ok(matcher) = query.compile() else { return };
            let content = doc.text().into_owned();
            let from = doc
                .rope()
                .char_to_byte(doc.selections(pane).primary().end());
            let Some(found) = matcher
                .next(&content, from)
                .or_else(|| matcher.next(&content, 0))
            else {
                return;
            };
            let rope = doc.rope();
            let next = Selection::new(rope.byte_to_char(found.start), rope.byte_to_char(found.end));
            let mut selections = doc.selections(pane).clone();
            if skip {
                if selections.is_multiple() {
                    selections.remove_primary();
                } else {
                    selections = Selections::single(next);
                }
            }
            selections.push(next);
            doc.set_selections(pane, selections);
        });
        if let Some(before) = before {
            self.added_carets.push(before);
            if self.added_carets.len() > 1000 {
                self.added_carets.remove(0);
            }
        }
    }

    pub fn expand_variables(&self, command: &str) -> String {
        let doc = self.current().map(|d| &d.doc);
        let path = doc.and_then(|d| d.path.clone());
        let show = |p: Option<&Path>| p.map(|p| p.display().to_string()).unwrap_or_default();
        let part = |p: Option<&std::ffi::OsStr>| {
            p.map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let word = doc
            .and_then(|d| {
                Some(d.slice(d.word_under_caret(self.focused, &self.settings.word_chars)?))
            })
            .unwrap_or_default();
        let head = doc.map_or(0, |d| d.selections(self.focused).primary().head);
        let line = doc.map_or(0, |d| d.caret_line(self.focused));
        let column = doc.map_or(0, |d| head - d.rope().line_to_char(line));
        let values = [
            ("file", show(path.as_deref())),
            ("dir", show(path.as_deref().and_then(Path::parent))),
            ("name", part(path.as_deref().and_then(Path::file_name))),
            ("stem", part(path.as_deref().and_then(Path::file_stem))),
            ("ext", part(path.as_deref().and_then(Path::extension))),
            ("word", word),
            ("line", (line + 1).to_string()),
            ("column", (column + 1).to_string()),
        ];
        let mut out = String::new();
        let mut rest = command;
        while let Some((before, tail)) = rest.split_once("${") {
            out.push_str(before);
            let known = tail
                .split_once('}')
                .and_then(|(name, after)| Some((&values.iter().find(|v| v.0 == name)?.1, after)));
            match known {
                Some((value, after)) => {
                    out.push_str(&crate::platform::quote(value));
                    rest = after;
                }
                None => {
                    out.push_str("${");
                    rest = tail;
                }
            }
        }
        out + rest
    }

    pub fn launch(&mut self, command: &str) {
        let expanded = self.expand_variables(command);
        if let Err(error) = crate::platform::run_shell(&expanded, self.directory().as_deref()) {
            self.toast(Tone::Error, error.to_string());
        }
    }
}
