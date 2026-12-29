use super::{App, Tone};
use crate::settings::{self, Session, SessionFile};
use bytepad_core::{
    document::{DiskStamp, Document, DocumentId, Pane},
    encoding, text,
};
use bytepad_i18n::t;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

impl App {
    fn describe(&self, id: DocumentId) -> Option<SessionFile> {
        let open = self.docs.get(&id)?;
        let doc = &open.doc;
        let caret = |pane| {
            let selection = doc.selections(pane).primary();
            (selection.anchor, selection.head)
        };
        let line = |at: usize| doc.rope().char_to_line(at.min(doc.len()));
        Some(SessionFile {
            path: doc.path.clone(),
            title: doc.title.clone(),
            snapshot: None,
            language: doc.language.clone(),
            encoding: doc.encoding.id.into(),
            eol: doc.eol,
            carets: Pane::ALL.map(caret),
            scroll: Pane::ALL.map(|p| doc.view(p).scroll.1),
            bookmarks: doc.bookmarked_lines().collect(),
            folds: doc
                .view(Pane::Main)
                .folded
                .iter()
                .map(|at| line(*at))
                .collect(),
            color: doc.color,
            pinned: doc.pinned,
            read_only: doc.user_read_only,
        })
    }

    pub fn session(&self) -> Session {
        let mut order: Vec<DocumentId> = Vec::new();
        for id in self.panes.iter().flat_map(|p| &p.tabs) {
            if !order.contains(id) && self.docs.get(id).is_some_and(|d| !d.doc.is_pristine()) {
                order.push(*id);
            }
        }
        let indices: HashMap<DocumentId, usize> =
            order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        Session {
            files: order.iter().filter_map(|id| self.describe(*id)).collect(),
            panes: Pane::ALL.map(|p| {
                self.panes[p as usize]
                    .tabs
                    .iter()
                    .filter_map(|id| indices.get(id).copied())
                    .collect()
            }),
            active: Pane::ALL.map(|p| {
                let current = self.panes[p as usize].current();
                current
                    .and_then(|id| indices.get(&id).copied())
                    .unwrap_or(0)
            }),
            second_focused: self.focused == Pane::Second,
            folders: self.folders.clone(),
            recent: self.recent.clone(),
            projects: self.projects.clone(),
            find_history: self.find.history.clone(),
            replace_history: self.find.replace_history.clone(),
        }
    }

    fn snapshot_path(&self, id: DocumentId) -> PathBuf {
        self.paths.snapshots().join(format!("{:x}.txt", id.0))
    }

    pub fn store_session(&mut self) -> bool {
        let mut session = self.session();
        let mut ok = true;
        let mut kept = HashSet::new();
        if self.settings.restore_session && self.settings.snapshot {
            let ids: Vec<DocumentId> = self.unique_tabs();
            for (id, entry) in ids.into_iter().zip(&mut session.files) {
                let Some(open) = self.docs.get(&id) else {
                    continue;
                };
                if !open.doc.is_modified() {
                    continue;
                }
                let path = self.snapshot_path(id);
                let revision = open.doc.revision();
                if self.snapshot_revisions.get(&id) != Some(&revision) || !path.exists() {
                    let written = fs::create_dir_all(self.paths.snapshots()).and_then(|()| {
                        bytepad_core::file::write_atomic(&path, open.doc.text().as_bytes())
                    });
                    match written {
                        Ok(()) => {
                            self.snapshot_revisions.insert(id, revision);
                        }
                        Err(error) => {
                            ok = false;
                            self.toast(Tone::Error, t!("error.snapshot", error = error));
                            continue;
                        }
                    }
                }
                kept.insert(path.clone());
                entry.snapshot = Some(path);
            }
        }
        if !self.settings.restore_session {
            session.files.clear();
            session.panes = Default::default();
        }
        let target = self.paths.session();
        let previous = fs::read(&target).ok();
        let next = serde_json::to_vec_pretty(&session).unwrap_or_default();
        if previous.as_deref() != Some(&next) {
            ok &= settings::store(&target, &session).is_ok();
        }
        if ok && let Ok(entries) = fs::read_dir(self.paths.snapshots()) {
            for path in entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| !kept.contains(p))
            {
                let _ = fs::remove_file(path);
            }
        }
        ok
    }

    fn unique_tabs(&self) -> Vec<DocumentId> {
        let mut order: Vec<DocumentId> = Vec::new();
        for id in self.panes.iter().flat_map(|p| &p.tabs) {
            if !order.contains(id) && self.docs.get(id).is_some_and(|d| !d.doc.is_pristine()) {
                order.push(*id);
            }
        }
        order
    }

    pub fn restore_session(&mut self) {
        if !self.persist {
            return;
        }
        let session: Session = settings::load(&self.paths.session());
        self.recent = session.recent.clone();
        self.folders = session
            .folders
            .iter()
            .filter(|f| f.is_dir())
            .cloned()
            .collect();
        self.projects = session.projects.clone();
        self.find.history = session.find_history.clone();
        self.find.replace_history = session.replace_history.clone();
        self.apply_session(&session);
    }

    pub fn apply_session(&mut self, session: &Session) {
        let ids: Vec<Option<DocumentId>> = session
            .files
            .iter()
            .map(|file| self.restore_file(file))
            .collect();
        for pane in Pane::ALL {
            let index = pane as usize;
            let wanted: Vec<DocumentId> = session.panes[index]
                .iter()
                .filter_map(|i| *ids.get(*i)?)
                .collect();
            for id in wanted {
                if !self.panes[index].tabs.contains(&id) {
                    self.panes[index].tabs.push(id);
                }
            }
            let active = ids.get(session.active[index]).copied().flatten();
            if let Some(at) = self.panes[index]
                .tabs
                .iter()
                .position(|id| Some(*id) == active)
            {
                self.panes[index].active = at;
            }
            self.panes[index].reveal_tab = true;
        }
        if self.panes[0].tabs.is_empty() {
            self.panes.swap(0, 1);
            self.panes[0].view = crate::editor::view::EditorView::new(Pane::Main);
            self.panes[1].view = crate::editor::view::EditorView::new(Pane::Second);
        }
        self.focused = if session.second_focused && self.is_split() {
            Pane::Second
        } else {
            Pane::Main
        };
        self.untitled = self.docs.values().filter(|d| d.doc.path.is_none()).count() as u32;
    }

    fn restore_file(&mut self, file: &SessionFile) -> Option<DocumentId> {
        if let Some(id) = file.path.as_deref().and_then(|p| self.find_open(p)) {
            return Some(id);
        }
        let stored = file
            .path
            .as_deref()
            .and_then(|p| self.read_document(p).ok());
        let snapshot = file.snapshot.as_deref().and_then(|p| fs::read(p).ok());
        let mut doc = match (stored, &snapshot) {
            (Some(doc), _) => doc,
            (None, Some(_)) => {
                self.next_id += 1;
                let mut doc = Document::new(DocumentId(self.next_id - 1), file.title.clone());
                doc.path = file.path.clone();
                doc.eol = file.eol;
                doc
            }
            (None, None) => return None,
        };
        if let Some(bytes) = snapshot {
            let stamp = file.path.as_deref().and_then(|p| DiskStamp::read(p).ok());
            doc = {
                let mut restored = Document::from_bytes(
                    doc.id(),
                    file.title.clone(),
                    &bytes,
                    Some(&encoding::UTF_8),
                );
                restored.path = doc.path.take();
                restored.stamp = stamp;
                restored.file_read_only = doc.file_read_only;
                restored.eol = file.eol;
                restored.encoding = encoding::by_id(&file.encoding).unwrap_or(&encoding::UTF_8);
                restored.mark_unsaved();
                restored
            };
        } else if let Some(encoding) =
            encoding::by_id(&file.encoding).filter(|e| *e != doc.encoding)
            && let Some(bytes) = doc.path.as_deref().and_then(|p| fs::read(p).ok())
        {
            doc.reload(&bytes, Some(encoding));
        }
        doc.language = file.language.clone();
        doc.color = file.color;
        doc.pinned = file.pinned;
        doc.user_read_only = file.read_only;
        doc.enable_journal(self.settings.plugins_enabled);
        let id = doc.id();
        let mut open = crate::editor::OpenDocument::new(doc, &self.registry);
        for line in &file.bookmarks {
            if *line < open.doc.rope().len_lines() {
                open.doc.set_bookmark(*line);
            }
        }
        for pane in Pane::ALL {
            let (anchor, head) = file.carets[pane as usize];
            open.doc.select(pane, anchor, head);
            let anchors = file
                .folds
                .iter()
                .filter(|line| **line < open.doc.rope().len_lines())
                .map(|line| text::line_start(open.doc.rope(), *line))
                .collect();
            open.doc.view_mut(pane).folded = anchors;
            open.doc.view_mut(pane).scroll.1 = file.scroll[pane as usize];
        }
        self.docs.insert(id, open);
        Some(id)
    }

    pub fn write_session_file(&self, path: &Path) -> std::io::Result<()> {
        let mut session = self.session();
        session.recent.clear();
        session.find_history.clear();
        session.replace_history.clear();
        settings::store(path, &session)
    }

    pub fn load_session_file(&mut self, path: &Path) {
        let parsed = fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| serde_json::from_slice::<Session>(&bytes).map_err(|e| e.to_string()));
        match parsed {
            Ok(session) => {
                for file in session.files.iter().filter_map(|f| f.path.as_deref()) {
                    self.open_path(file);
                }
                for folder in session.folders {
                    self.add_folder(folder);
                }
            }
            Err(error) => self.toast(
                Tone::Error,
                t!("error.open", file = path.display(), error = error),
            ),
        }
    }
}
