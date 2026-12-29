use super::{App, Tone, jobs::Purpose};
use crate::plugins::plugin_id;
use crate::{cli::FileTarget, editor::OpenDocument, settings::FileWatch};
use bytepad_core::{
    document::{DiskStamp, Document, DocumentId, Pane},
    encoding::{self, TextEncoding},
    file, text,
};
use bytepad_i18n::t;
use bytepad_plugin::Event;
use std::{
    collections::VecDeque,
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CloseScope {
    All,
    Others,
    Unpinned,
    Left,
    Right,
    Unchanged,
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn is_writable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        fs::OpenOptions::new().append(true).open(path).is_ok()
    }
    #[cfg(not(unix))]
    {
        fs::metadata(path).is_ok_and(|m| !m.permissions().readonly())
    }
}

impl App {
    fn take_id(&mut self) -> DocumentId {
        let id = DocumentId(self.next_id);
        self.next_id += 1;
        id
    }

    pub fn new_document(&mut self) -> DocumentId {
        let id = self.take_id();
        self.untitled += 1;
        let mut doc = Document::new(id, t!("untitled", n = self.untitled));
        doc.eol = self.settings.new_eol;
        doc.encoding = encoding::by_id(&self.settings.new_encoding).unwrap_or(&encoding::UTF_8);
        doc.language = self.settings.new_language.clone();
        self.insert_document(doc, self.focused);
        id
    }

    pub fn insert_document(&mut self, doc: Document, pane: Pane) {
        let id = doc.id();
        let open = OpenDocument::new(doc, &self.registry);
        self.docs.insert(id, open);
        let pane = if self.panes[pane as usize].tabs.is_empty() {
            Pane::Main
        } else {
            pane
        };
        let state = &mut self.panes[pane as usize];
        let index = if state.tabs.is_empty() { 0 } else { state.active + 1 };
        state.tabs.insert(index, id);
        state.active = usize::MAX;
        self.activate(pane, index);
    }

    pub fn detect_language(&self, path: Option<&Path>, first_line: &str) -> String {
        let name = path.map(file_name).unwrap_or_default();
        let custom = name
            .match_indices('.')
            .find_map(|(at, _)| self.settings.extensions.get(&name[at + 1..].to_lowercase()));
        custom
            .cloned()
            .or_else(|| self.registry.detect(&name, first_line))
            .unwrap_or_default()
    }

    pub fn find_open(&self, path: &Path) -> Option<DocumentId> {
        self.docs
            .values()
            .find(|d| d.doc.path.as_deref() == Some(path))
            .map(|d| d.doc.id())
    }

    pub fn open_path(&mut self, path: &Path) -> Option<DocumentId> {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        let path = dunce(fs::canonicalize(&path).unwrap_or(path));
        if let Some(id) = self.find_open(&path) {
            self.activate_document(id);
            return Some(id);
        }
        let doc = match self.read_document(&path) {
            Ok(doc) => doc,
            Err(error) => {
                self.toast(Tone::Error, t!("error.open", file = path.display(), error = error));
                return None;
            }
        };
        let id = doc.id();
        let replace = self
            .current_id()
            .filter(|c| self.docs.get(c).is_some_and(|d| d.doc.is_pristine()));
        self.insert_document(doc, self.focused);
        if let Some(old) = replace
            && self.docs.len() == 2
        {
            self.remove_document(old);
        }
        self.remember(path);
        self.notify(Event::DocumentOpened {
            document: plugin_id(id),
        });
        Some(id)
    }

    pub fn read_document(&mut self, path: &Path) -> std::io::Result<Document> {
        let meta = fs::metadata(path)?;
        if meta.is_dir() {
            return Err(std::io::ErrorKind::IsADirectory.into());
        }
        let limit = self.settings.large_file_mb.max(1) * 1024 * 1024;
        let bytes = fs::read(path)?;
        let chosen = (!self.settings.detect_encoding).then_some(&encoding::UTF_8);
        let id = self.take_id();
        let mut doc = Document::from_bytes(id, file_name(path), &bytes, chosen);
        if doc.rope().len_lines() == 1 {
            doc.eol = self.settings.new_eol;
        }
        doc.path = Some(path.to_owned());
        doc.stamp = DiskStamp::read(path).ok();
        doc.file_read_only = !is_writable(path);
        if meta.len() < limit {
            doc.language = self.detect_language(Some(path), &text::line_text(doc.rope(), 0));
        }
        Ok(doc)
    }

    pub fn open_targets(&mut self, targets: Vec<FileTarget>, read_only: bool, language: Option<&str>) {
        for target in targets {
            if target.path.is_dir() {
                self.add_folder(target.path);
                continue;
            }
            let id = if target.path.exists() {
                self.open_path(&target.path)
            } else {
                let id = self.new_document();
                if let Some(open) = self.docs.get_mut(&id) {
                    open.doc.title = file_name(&target.path);
                    open.doc.path = std::path::absolute(&target.path).ok();
                    open.doc.mark_unsaved();
                }
                let guessed = self.detect_language(Some(&target.path), "");
                self.set_language(id, &guessed);
                Some(id)
            };
            let Some(id) = id else { continue };
            if let Some(line) = target.line {
                self.go_to(id, line.saturating_sub(1), target.column.unwrap_or(1).saturating_sub(1));
            }
            if let Some(language) = language {
                self.set_language(id, language);
            }
            if let Some(open) = self.docs.get_mut(&id).filter(|_| read_only) {
                open.doc.user_read_only = true;
            }
        }
    }

    pub fn go_to(&mut self, id: DocumentId, line: usize, column: usize) {
        if !self.activate_document(id) {
            return;
        }
        self.edit(|doc, pane| {
            let line = line.min(doc.rope().len_lines() - 1);
            let start = text::line_start(doc.rope(), line);
            let at = (start + column).min(text::line_end(doc.rope(), line));
            doc.set_caret(pane, at);
        });
    }

    pub fn set_language(&mut self, id: DocumentId, language: &str) {
        if let Some(open) = self.docs.get_mut(&id) {
            open.set_language(language, &self.registry);
            self.notify(Event::LanguageChanged {
                document: plugin_id(id),
            });
        }
    }

    pub fn remember(&mut self, path: PathBuf) {
        self.recent.retain(|p| *p != path);
        self.recent.insert(0, path);
        self.recent.truncate(self.settings.recent_limit);
    }

    pub fn add_folder(&mut self, path: PathBuf) {
        if !self.folders.contains(&path) {
            self.folders.push(path);
        }
        self.settings.panel = Some(crate::settings::Panel::Workspace);
    }

    pub fn directory(&self) -> Option<PathBuf> {
        self.current()
            .and_then(|d| d.doc.path.as_deref()?.parent().map(Path::to_owned))
            .or_else(|| self.recent.first().and_then(|p| p.parent().map(Path::to_owned)))
    }

    pub fn save(&mut self, id: DocumentId) -> bool {
        let Some(open) = self.docs.get(&id) else {
            return false;
        };
        match open.doc.path.clone() {
            Some(path) => self.save_to(id, path),
            None => {
                self.save_as(id);
                false
            }
        }
    }

    pub fn save_as(&mut self, id: DocumentId) {
        let Some(open) = self.docs.get(&id) else {
            return;
        };
        let name = match &open.doc.path {
            Some(path) => file_name(path),
            None => {
                let extension = open
                    .language()
                    .and_then(|l| l.definition().extensions.first().cloned())
                    .unwrap_or_else(|| "txt".into());
                format!("{}.{extension}", open.doc.title)
            }
        };
        self.jobs.pick(Purpose::SaveAs(id), self.directory(), Some(name));
    }

    pub fn save_to(&mut self, id: DocumentId, path: PathBuf) -> bool {
        self.notify(Event::BeforeSave {
            document: plugin_id(id),
            path: path.display().to_string(),
        });
        let Some(open) = self.docs.get(&id) else {
            return false;
        };
        let bytes = match open.doc.encode() {
            Ok(bytes) => bytes,
            Err(lost) => {
                self.dialogs.lossy_save = Some((id, path, lost.count));
                return false;
            }
        };
        self.write_document(id, path, &bytes)
    }

    pub fn write_document(&mut self, id: DocumentId, path: PathBuf, bytes: &[u8]) -> bool {
        if self.settings.backup && path.exists() {
            let mut backup = path.clone().into_os_string();
            backup.push(".bak");
            if let Err(error) = fs::copy(&path, &backup) {
                self.toast(Tone::Error, t!("error.save", file = path.display(), error = error));
                return false;
            }
        }
        if let Err(error) = file::write_atomic(&path, bytes) {
            self.toast(Tone::Error, t!("error.save", file = path.display(), error = error));
            return false;
        }
        let renamed = self.docs.get(&id).is_some_and(|d| d.doc.path.as_deref() != Some(&path));
        let first = self
            .docs
            .get(&id)
            .map(|d| text::line_text(d.doc.rope(), 0))
            .unwrap_or_default();
        let language = self.detect_language(Some(&path), &first);
        if let Some(open) = self.docs.get_mut(&id) {
            open.doc.stamp = DiskStamp::read(&path).ok();
            open.doc.title = file_name(&path);
            open.doc.file_read_only = false;
            open.doc.path = Some(path.clone());
            open.doc.mark_saved();
            if renamed && !language.is_empty() {
                open.set_language(&language, &self.registry);
            }
        }
        if renamed {
            self.remember(path);
        }
        self.notify(Event::DocumentSaved {
            document: plugin_id(id),
        });
        true
    }

    pub fn save_copy(&mut self, id: DocumentId, path: &Path) {
        let Some(open) = self.docs.get(&id) else {
            return;
        };
        let outcome = open
            .doc
            .encode()
            .map_err(|e| e.to_string())
            .and_then(|bytes| file::write_atomic(path, &bytes).map_err(|e| e.to_string()));
        self.report(outcome, t!("toast.copy_saved"));
    }

    pub fn save_all(&mut self) {
        let mut ids: Vec<DocumentId> = self
            .docs
            .values()
            .filter(|d| d.doc.is_modified() && d.doc.path.is_some())
            .map(|d| d.doc.id())
            .collect();
        ids.sort();
        for id in ids {
            self.save(id);
        }
        let untitled = self.docs.values().find(|d| d.doc.is_modified() && d.doc.path.is_none());
        if let Some(id) = untitled.map(|d| d.doc.id()) {
            self.save_as(id);
        }
    }

    pub fn reload(&mut self, id: DocumentId, encoding: Option<&'static TextEncoding>) {
        let Some(open) = self.docs.get_mut(&id) else {
            return;
        };
        let Some(path) = open.doc.path.clone() else {
            return;
        };
        match fs::read(&path) {
            Ok(bytes) => {
                open.doc.reload(&bytes, encoding);
                open.doc.stamp = DiskStamp::read(&path).ok();
            }
            Err(error) => self.toast(Tone::Error, t!("error.open", file = path.display(), error = error)),
        }
    }

    pub fn rename(&mut self, id: DocumentId, name: &str) {
        let Some(open) = self.docs.get_mut(&id) else {
            return;
        };
        let name = name.trim();
        if name.is_empty() || name.contains(['/', '\\']) {
            return;
        }
        let Some(old) = open.doc.path.clone() else {
            open.doc.title = name.to_owned();
            return;
        };
        let new = old.with_file_name(name);
        if new == old {
            return;
        }
        if new.exists() && !is_same_file(&old, &new) {
            self.toast(Tone::Error, t!("error.exists", file = new.display()));
            return;
        }
        if let Err(error) = fs::rename(&old, &new) {
            self.toast(Tone::Error, error.to_string());
            return;
        }
        let first = text::line_text(open.doc.rope(), 0);
        open.doc.title = file_name(&new);
        open.doc.path = Some(new.clone());
        let language = self.detect_language(Some(&new), &first);
        self.set_language(id, &language);
        self.recent.retain(|p| *p != old);
        self.remember(new);
    }

    pub fn trash(&mut self, id: DocumentId) {
        let Some(path) = self.docs.get(&id).and_then(|d| d.doc.path.clone()) else {
            return;
        };
        match trash::delete(&path) {
            Ok(()) => self.remove_document(id),
            Err(error) => self.toast(Tone::Error, error.to_string()),
        }
    }

    pub fn close_tab(&mut self, pane: Pane, index: usize) {
        let Some(id) = self.panes[pane as usize].tabs.get(index).copied() else {
            return;
        };
        let cloned = self.panes[pane.other() as usize].tabs.contains(&id);
        if cloned {
            self.remove_tab(pane, id);
        } else {
            self.request_close(vec![id]);
        }
    }

    pub fn close_scope(&mut self, scope: CloseScope) {
        let pane = self.focused;
        let state = self.pane();
        let active = state.active;
        let tabs = state.tabs.clone();
        let ids: Vec<DocumentId> = match scope {
            CloseScope::All => {
                let mut all: Vec<_> = self.docs.keys().copied().collect();
                all.sort();
                all
            }
            CloseScope::Others => {
                let mut all: Vec<_> = self
                    .docs
                    .keys()
                    .copied()
                    .filter(|id| Some(id) != tabs.get(active))
                    .collect();
                all.sort();
                all
            }
            CloseScope::Unpinned => self
                .docs
                .values()
                .filter(|d| !d.doc.pinned)
                .map(|d| d.doc.id())
                .collect(),
            CloseScope::Left => tabs[..active.min(tabs.len())].to_vec(),
            CloseScope::Right => tabs[(active + 1).min(tabs.len())..].to_vec(),
            CloseScope::Unchanged => self
                .docs
                .values()
                .filter(|d| !d.doc.is_modified())
                .map(|d| d.doc.id())
                .collect(),
        };
        let _ = pane;
        self.request_close(ids);
    }

    pub fn request_close(&mut self, ids: Vec<DocumentId>) {
        self.closing.queue = ids.into();
        self.closing.exit = false;
        self.continue_closing();
    }

    pub fn request_exit(&mut self) {
        if self.persist && self.settings.restore_session && self.settings.snapshot {
            self.last_snapshot = std::time::Instant::now();
            if self.store_session() {
                self.exiting = true;
                return;
            }
        }
        let mut ids: Vec<_> = self
            .docs
            .values()
            .filter(|d| d.doc.is_modified())
            .map(|d| d.doc.id())
            .collect();
        ids.sort();
        self.closing.queue = ids.into();
        self.closing.exit = true;
        self.continue_closing();
    }

    pub fn cancel_closing(&mut self) {
        self.closing.queue = VecDeque::new();
        self.closing.exit = false;
        self.closing.asking = None;
    }

    pub fn continue_closing(&mut self) {
        self.closing.asking = None;
        while let Some(id) = self.closing.queue.front().copied() {
            let Some(open) = self.docs.get(&id) else {
                self.closing.queue.pop_front();
                continue;
            };
            if open.doc.is_modified() && !(open.doc.path.is_none() && open.doc.is_empty()) {
                self.closing.asking = Some(id);
                self.activate_document(id);
                return;
            }
            self.closing.queue.pop_front();
            if !self.closing.exit {
                self.remove_document(id);
            }
        }
        if std::mem::take(&mut self.closing.exit) {
            self.exiting = true;
        }
    }

    pub fn discard_and_continue(&mut self, id: DocumentId) {
        self.closing.queue.retain(|q| *q != id);
        if !self.closing.exit {
            self.remove_document(id);
        }
        self.continue_closing();
    }

    fn remove_tab(&mut self, pane: Pane, id: DocumentId) {
        let state = &mut self.panes[pane as usize];
        let Some(index) = state.tabs.iter().position(|t| *t == id) else {
            return;
        };
        state.tabs.remove(index);
        if state.active > index || state.active >= state.tabs.len() {
            state.active = state.active.saturating_sub(1);
        }
        state.view.reset();
        state.reveal_tab = true;
        if self.panes[0].tabs.is_empty() && !self.panes[1].tabs.is_empty() {
            for id in &self.panes[1].tabs {
                if let Some(open) = self.docs.get_mut(id) {
                    open.doc.copy_view(Pane::Second);
                }
            }
            self.panes[0].tabs = std::mem::take(&mut self.panes[1].tabs);
            self.panes[0].active = std::mem::take(&mut self.panes[1].active);
            self.focused = Pane::Main;
        }
        if self.panes[self.focused as usize].tabs.is_empty() {
            self.focused = Pane::Main;
        }
        self.completion = None;
        self.focus_editor = true;
    }

    pub fn remove_document(&mut self, id: DocumentId) {
        for pane in Pane::ALL {
            self.remove_tab(pane, id);
        }
        if let Some(open) = self.docs.remove(&id)
            && let Some(path) = open.doc.path
        {
            self.remember(path);
        }
        self.snapshot_revisions.remove(&id);
        self.notify(Event::DocumentClosed {
            document: plugin_id(id),
        });
        if self.panes[0].tabs.is_empty() {
            self.new_document();
        } else {
            self.notify_activation();
        }
    }

    pub fn move_to_other(&mut self, clone: bool) {
        let pane = self.focused;
        let Some(id) = self.current_id() else { return };
        let other = pane.other();
        if !clone && self.panes[pane as usize].tabs.len() == 1 && self.panes[other as usize].tabs.is_empty() {
            return;
        }
        if let Some(open) = self.docs.get_mut(&id) {
            open.doc.copy_view(pane);
        }
        let existing = self.panes[other as usize].tabs.iter().position(|t| *t == id);
        let index = existing.unwrap_or_else(|| {
            self.panes[other as usize].tabs.push(id);
            self.panes[other as usize].tabs.len() - 1
        });
        if !clone {
            self.remove_tab(pane, id);
        }
        if self.is_split() {
            self.activate(other, index);
        } else {
            self.activate_document(id);
        }
    }

    pub fn show_side_by_side(&mut self, left: DocumentId, right: DocumentId) {
        if left == right {
            return;
        }
        for (pane, id) in [(Pane::Main, left), (Pane::Second, right)] {
            if !self.panes[pane as usize].tabs.contains(&id) {
                self.panes[pane as usize].tabs.push(id);
            }
            self.remove_tab(pane.other(), id);
        }
        for (pane, id) in [(Pane::Second, right), (Pane::Main, left)] {
            if let Some(index) = self.panes[pane as usize].tabs.iter().position(|tab| *tab == id) {
                self.activate(pane, index);
            }
        }
    }

    pub fn move_tab(&mut self, from: (Pane, usize), to: (Pane, usize)) {
        let Some(id) = self.panes[from.0 as usize].tabs.get(from.1).copied() else {
            return;
        };
        if from.0 == to.0 {
            let tabs = &mut self.panes[from.0 as usize].tabs;
            tabs.remove(from.1);
            let index = to.1.min(tabs.len());
            tabs.insert(index, id);
            self.activate(from.0, index);
        } else if self.panes[to.0 as usize].tabs.contains(&id) {
            self.remove_tab(from.0, id);
            self.activate_document(id);
        } else {
            if let Some(open) = self.docs.get_mut(&id) {
                open.doc.copy_view(from.0);
            }
            let tabs = &mut self.panes[to.0 as usize].tabs;
            tabs.insert(to.1.min(tabs.len()), id);
            self.remove_tab(from.0, id);
            self.activate_document(id);
        }
    }

    pub(super) fn check_files(&mut self) {
        let mut changed = Vec::new();
        for open in self.docs.values() {
            let doc = &open.doc;
            let (Some(path), Some(known)) = (&doc.path, doc.stamp) else {
                continue;
            };
            if !doc.monitoring && self.settings.watch == FileWatch::Off {
                continue;
            }
            match DiskStamp::read(path) {
                Ok(stamp) if stamp != known => changed.push((doc.id(), Some(stamp))),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => changed.push((doc.id(), None)),
                _ => {}
            }
        }
        for (id, stamp) in changed {
            self.file_changed(id, stamp);
        }
    }

    fn file_changed(&mut self, id: DocumentId, stamp: Option<DiskStamp>) {
        let Some(open) = self.docs.get_mut(&id) else {
            return;
        };
        let known = open.doc.stamp;
        open.doc.stamp = stamp;
        let Some(stamp) = stamp else {
            open.doc.mark_unsaved();
            let title = open.doc.title.clone();
            self.toast(Tone::Info, t!("toast.file_gone", file = title));
            return;
        };
        if open.doc.monitoring {
            self.follow(id, known.map_or(0, |k| k.len), stamp.len);
            return;
        }
        let modified = open.doc.is_modified();
        if self.settings.watch == FileWatch::Reload && !modified {
            self.reload(id, None);
        } else if !self.dialogs.changed_files.contains(&id) {
            self.dialogs.changed_files.push(id);
        }
    }

    fn follow(&mut self, id: DocumentId, from: u64, to: u64) {
        let plain = self
            .docs
            .get(&id)
            .is_some_and(|d| d.doc.encoding.id.starts_with("utf-8"));
        let grown = (plain && to > from).then(|| self.read_tail(id, from)).flatten();
        match grown {
            Some(added) => {
                if let Some(open) = self.docs.get_mut(&id) {
                    open.doc.append_from_disk(&added);
                }
            }
            None => self.reload(id, None),
        }
        if let Some(open) = self.docs.get_mut(&id) {
            let end = open.doc.len();
            for pane in Pane::ALL {
                open.doc.set_caret(pane, end);
            }
        }
        for state in &mut self.panes {
            if state.current() == Some(id) {
                state.view.reveal();
            }
        }
    }

    fn read_tail(&self, id: DocumentId, from: u64) -> Option<String> {
        let path = self.docs.get(&id)?.doc.path.clone()?;
        let mut file = fs::File::open(path).ok()?;
        file.seek(SeekFrom::Start(from)).ok()?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).ok()?;
        String::from_utf8(bytes).ok()
    }
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

pub fn dunce(path: PathBuf) -> PathBuf {
    if !cfg!(windows) {
        return path;
    }
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}
