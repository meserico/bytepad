use super::{App, Tone, jobs::Message};
use crate::{settings::Step, ui::dialogs::FindTab};
use bytepad_core::{
    document::{Document, DocumentId, Pane},
    encoding,
    file::{self, FileSearch, LineHit},
    history::EditKind,
    search::{Matcher, Query},
    selection::Selection,
    text,
    transaction::Transaction,
};
use bytepad_i18n::t;
use std::{
    collections::HashSet,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

#[derive(Clone, Debug)]
pub enum Source {
    File(PathBuf),
    Document(DocumentId, String),
}

#[derive(Clone, Debug)]
pub struct FileHits {
    pub source: Source,
    pub hits: Vec<LineHit>,
}

#[derive(Default)]
pub struct Results {
    pub visible: bool,
    pub query: String,
    pub files: Vec<FileHits>,
    pub collapsed: HashSet<usize>,
    pub selected: Option<(usize, usize)>,
    pub running: bool,
    pub total: usize,
    search: u64,
    cancel: Arc<AtomicBool>,
}

impl Results {
    fn begin(&mut self, query: &str) -> (u64, Arc<AtomicBool>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::default();
        self.search += 1;
        self.visible = true;
        self.query = query.to_owned();
        self.files.clear();
        self.collapsed.clear();
        self.selected = None;
        self.total = 0;
        (self.search, self.cancel.clone())
    }

    pub fn stop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn add(&mut self, search: u64, hits: FileHits) {
        if search == self.search {
            self.total += hits.hits.iter().map(|h| h.ranges.len()).sum::<usize>();
            self.files.push(hits);
        }
    }

    pub fn clear(&mut self) {
        self.stop();
        self.files.clear();
        self.total = 0;
    }
}

pub struct FindState {
    pub query: Query,
    pub replacement: String,
    pub wrap: bool,
    pub backward: bool,
    pub in_selection: bool,
    pub bookmark: bool,
    pub purge: bool,
    pub mark_style: usize,
    pub directory: String,
    pub filters: String,
    pub recursive: bool,
    pub hidden: bool,
    pub history: Vec<String>,
    pub replace_history: Vec<String>,
    pub incremental: bool,
    pub focus: bool,
    pub message: Option<(Tone, String)>,
    pub scope: Option<Range<usize>>,
    compiled: Option<(Query, Matcher)>,
    highlight: bool,
}

impl Default for FindState {
    fn default() -> Self {
        Self {
            query: Query::default(),
            replacement: String::new(),
            wrap: true,
            backward: false,
            in_selection: false,
            bookmark: false,
            purge: false,
            mark_style: 0,
            directory: String::new(),
            filters: String::new(),
            recursive: true,
            hidden: false,
            history: Vec::new(),
            replace_history: Vec::new(),
            incremental: false,
            focus: false,
            message: None,
            scope: None,
            compiled: None,
            highlight: false,
        }
    }
}

fn remember(history: &mut Vec<String>, entry: &str) {
    if entry.is_empty() {
        return;
    }
    history.retain(|h| h != entry);
    history.insert(0, entry.to_owned());
    history.truncate(20);
}

impl FindState {
    pub fn set_query(&mut self, query: Query) {
        self.query = query;
    }

    pub fn highlighter(&self) -> Option<&Matcher> {
        self.compiled
            .as_ref()
            .filter(|_| self.highlight)
            .map(|c| &c.1)
    }

    pub fn dismiss_highlight(&mut self) {
        self.highlight = false;
    }

    pub fn prepare(&mut self) -> bool {
        if self.compiled.as_ref().is_none_or(|c| c.0 != self.query) {
            self.compiled = None;
            match self.query.compile() {
                Ok(matcher) => self.compiled = Some((self.query.clone(), matcher)),
                Err(error) => {
                    self.highlight = false;
                    if !self.query.pattern.is_empty() {
                        self.message = Some((Tone::Error, t!("find.invalid", error = error)));
                    }
                    return false;
                }
            }
        }
        self.message = None;
        self.highlight = true;
        true
    }

    fn matcher(&mut self) -> Option<&Matcher> {
        if !self.prepare() {
            return None;
        }
        let pattern = self.query.pattern.clone();
        remember(&mut self.history, &pattern);
        self.compiled.as_ref().map(|c| &c.1)
    }
}

fn byte_range(doc: &Document, range: &Range<usize>) -> Range<usize> {
    doc.rope().char_to_byte(range.start.min(doc.len()))
        ..doc.rope().char_to_byte(range.end.min(doc.len()))
}

fn char_range(doc: &Document, range: &Range<usize>) -> Range<usize> {
    doc.rope().byte_to_char(range.start)..doc.rope().byte_to_char(range.end)
}

impl App {
    pub fn open_find(&mut self, tab: FindTab) {
        let pane = self.focused;
        let target = self.current().map(|open| {
            let selection = open.doc.selections(pane).primary();
            let block = open.doc.has_multiline_selection(pane) || selection.len() > 1024;
            let word = open.doc.word_under_caret(pane, &self.settings.word_chars);
            (selection, block, word.map(|range| open.doc.slice(range)))
        });
        if let Some((selection, block, word)) = target {
            if block {
                self.find.in_selection = !selection.is_empty();
                self.find.scope = Some(selection.range());
            } else {
                self.find.in_selection = false;
                self.find.scope = None;
                if let Some(word) = word {
                    self.find.query.pattern = word;
                    if self.find.query.mode == bytepad_core::search::SearchMode::Regex {
                        self.find.query.mode = bytepad_core::search::SearchMode::Normal;
                    }
                }
            }
        }
        if self.find.directory.is_empty() {
            self.find.directory = self
                .directory()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
        }
        self.dialogs.find = Some(tab);
        self.find.focus = true;
        self.find.message = None;
    }

    fn scope(&self, doc: &Document) -> Range<usize> {
        match &self.find.scope {
            Some(scope) if self.find.in_selection => {
                scope.start.min(doc.len())..scope.end.min(doc.len())
            }
            _ => 0..doc.len(),
        }
    }

    pub fn find_step(&mut self, forward: bool) -> bool {
        self.find_from(forward, None)
    }

    pub fn find_from(&mut self, forward: bool, origin: Option<usize>) -> bool {
        if self.recorder.active && origin.is_none() {
            self.recorder.steps.push(Step::Find {
                query: self.find.query.clone(),
                forward,
            });
        }
        let pane = self.focused;
        if self.find.matcher().is_none() {
            return false;
        }
        let Some((_, matcher)) = &self.find.compiled else {
            return false;
        };
        let Some(open) = self.current() else {
            return false;
        };
        let doc = &open.doc;
        let scope = byte_range(doc, &self.scope(doc));
        let content = doc.text();
        let selection = doc.selections(pane).primary();
        let inside = |r: &Range<usize>| r.start >= scope.start && r.end <= scope.end;
        let current = byte_range(doc, &selection.range());
        let (found, wrapped) = if forward {
            let from = origin
                .map_or(current.end, |o| doc.rope().char_to_byte(o))
                .max(scope.start);
            let mut found = matcher.next(&content, from);
            if let Some(empty) = found
                .clone()
                .filter(|r| r.is_empty() && r.start == current.start && selection.is_empty())
            {
                let step = content[empty.end..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
                found = (empty.end + step <= content.len())
                    .then(|| matcher.next(&content, empty.end + step))
                    .flatten();
            }
            match found.filter(inside) {
                Some(found) => (Some(found), false),
                None if self.find.wrap => {
                    (matcher.next(&content, scope.start).filter(inside), true)
                }
                None => (None, false),
            }
        } else {
            match matcher
                .previous(&content, current.start.min(scope.end))
                .filter(inside)
            {
                Some(found) => (Some(found), false),
                None if self.find.wrap => {
                    (matcher.previous(&content, scope.end).filter(inside), true)
                }
                None => (None, false),
            }
        };
        let found = found.map(|r| char_range(doc, &r));
        drop(content);
        match found {
            Some(range) => {
                self.edit(|doc, pane| doc.select(pane, range.start, range.end));
                if wrapped {
                    self.find.message = Some((Tone::Info, t!("find.wrapped").into()));
                }
                true
            }
            None => {
                let text = t!("find.none", text = self.find.query.pattern);
                if self.dialogs.find.is_none() && !self.find.incremental {
                    self.toast(Tone::Info, text.clone());
                }
                self.find.message = Some((Tone::Error, text));
                false
            }
        }
    }

    pub fn count_matches(&mut self) {
        if self.find.matcher().is_none() {
            return;
        }
        let Some((_, matcher)) = &self.find.compiled else {
            return;
        };
        let Some(open) = self.current() else { return };
        let scope = byte_range(&open.doc, &self.scope(&open.doc));
        let content = open.doc.text();
        let count = matcher.iter(&content, scope).count();
        self.find.message = Some((Tone::Info, t!("find.count", count = count)));
    }

    pub fn replace_one(&mut self) {
        if self.find.matcher().is_none() {
            return;
        }
        remember(
            &mut self.find.replace_history,
            &self.find.replacement.clone(),
        );
        let Some((_, matcher)) = &self.find.compiled else {
            return;
        };
        let Some(open) = self.current() else { return };
        let doc = &open.doc;
        let selection = doc.selections(self.focused).primary();
        let current = byte_range(doc, &selection.range());
        let content = doc.text();
        let replacement = matcher
            .next(&content, current.start)
            .filter(|found| *found == current)
            .map(|found| matcher.replacement(&content, &found, &self.find.replacement));
        drop(content);
        if let Some(new) = replacement {
            self.edit(|doc, pane| {
                let range = doc.selections(pane).primary().range();
                let tx = Transaction::replace(doc.rope(), range.start, range.end, &new);
                let end = range.start + new.chars().count();
                doc.apply(
                    pane,
                    tx,
                    Some(bytepad_core::selection::Selections::caret(end)),
                    EditKind::Other,
                )
            });
        }
        self.find_step(!self.find.backward);
    }

    fn replace_in(&mut self, id: DocumentId, pane: Pane, scoped: bool) -> usize {
        let Some((_, matcher)) = &self.find.compiled else {
            return 0;
        };
        let Some(open) = self.docs.get(&id) else {
            return 0;
        };
        let doc = &open.doc;
        let scope = if scoped {
            byte_range(doc, &self.scope(doc))
        } else {
            0..doc.rope().len_bytes()
        };
        let content = doc.text();
        let edits: Vec<_> = matcher
            .replace_all(&content, scope, &self.find.replacement)
            .into_iter()
            .map(|(range, new)| {
                let range = char_range(doc, &range);
                (range.start, range.end, new)
            })
            .collect();
        drop(content);
        let count = edits.len();
        let tx = Transaction::replace_all(doc.rope(), edits);
        if let Some(open) = self.docs.get_mut(&id)
            && open.doc.is_read_only()
        {
            return 0;
        }
        if let Some(scope) = self.find.scope.as_mut().filter(|_| scoped) {
            use bytepad_core::transaction::Bias;
            *scope = tx.map(scope.start, Bias::Before)..tx.map(scope.end, Bias::After);
        }
        if let Some(open) = self.docs.get_mut(&id) {
            open.doc.apply(pane, tx, None, EditKind::Other);
        }
        count
    }

    pub fn replace_all_current(&mut self) {
        if self.recorder.active {
            self.recorder.steps.push(Step::ReplaceAll {
                query: self.find.query.clone(),
                with: self.find.replacement.clone(),
            });
        }
        if self.find.matcher().is_none() {
            return;
        }
        remember(
            &mut self.find.replace_history,
            &self.find.replacement.clone(),
        );
        let Some(id) = self.current_id() else { return };
        let count = self.replace_in(id, self.focused, true);
        self.find.message = Some((Tone::Info, t!("find.replaced", count = count)));
    }

    pub fn replace_all_open(&mut self) {
        if self.find.matcher().is_none() {
            return;
        }
        remember(
            &mut self.find.replace_history,
            &self.find.replacement.clone(),
        );
        let ids: Vec<DocumentId> = self.docs.keys().copied().collect();
        let count: usize = ids
            .into_iter()
            .map(|id| self.replace_in(id, Pane::Main, false))
            .sum();
        self.find.message = Some((Tone::Info, t!("find.replaced", count = count)));
    }

    pub fn mark_all(&mut self) {
        if self.find.matcher().is_none() {
            return;
        }
        let Some((_, matcher)) = &self.find.compiled else {
            return;
        };
        let Some(id) = self.current_id() else { return };
        let Some(open) = self.docs.get(&id) else {
            return;
        };
        let scope = byte_range(&open.doc, &self.scope(&open.doc));
        let content = open.doc.text();
        let ranges: Vec<_> = matcher
            .iter(&content, scope)
            .map(|r| char_range(&open.doc, &r))
            .collect();
        drop(content);
        let (style, purge, bookmark) = (self.find.mark_style, self.find.purge, self.find.bookmark);
        if let Some(open) = self.docs.get_mut(&id) {
            if purge {
                open.doc.clear_marks(Some(style));
            }
            if bookmark {
                for range in &ranges {
                    let line = open.doc.rope().char_to_line(range.start);
                    open.doc.set_bookmark(line);
                }
            }
            let count = ranges.len();
            open.doc.add_marks(style, ranges);
            self.find.message = Some((Tone::Info, t!("find.count", count = count)));
        }
    }

    pub fn find_all(&mut self, everywhere: bool) {
        if self.find.matcher().is_none() {
            return;
        }
        let pattern = self.find.query.pattern.clone();
        let (search, _) = self.results.begin(&pattern);
        let Some((_, matcher)) = &self.find.compiled else {
            return;
        };
        let ids: Vec<DocumentId> = if everywhere {
            self.panes
                .iter()
                .flat_map(|p| p.tabs.iter().copied())
                .collect()
        } else {
            self.current_id().into_iter().collect()
        };
        let mut seen = HashSet::new();
        for id in ids.into_iter().filter(|id| seen.insert(*id)) {
            let Some(open) = self.docs.get(&id) else {
                continue;
            };
            let hits = file::hits(matcher, &open.doc.text());
            if !hits.is_empty() {
                let source = Source::Document(id, open.doc.title.clone());
                self.results.add(search, FileHits { source, hits });
            }
        }
        self.find.message = Some((Tone::Info, t!("find.count", count = self.results.total)));
        self.dialogs.find = None;
    }

    pub fn find_in_files(&mut self, replace: bool) {
        if self.find.matcher().is_none() {
            return;
        }
        let root = PathBuf::from(self.find.directory.trim());
        if !root.is_dir() {
            self.find.message = Some((Tone::Error, t!("find.no_folder").into()));
            return;
        }
        let Ok(matcher) = self.find.query.compile() else {
            return;
        };
        let pattern = self.find.query.pattern.clone();
        let (search, cancel) = self.results.begin(&pattern);
        self.results.running = true;
        let settings = FileSearch {
            root,
            filters: self.find.filters.clone(),
            recursive: self.find.recursive,
            hidden: self.find.hidden,
            max_size: self.settings.large_file_mb.max(1) * 1024 * 1024,
        };
        let template = replace.then(|| self.find.replacement.clone());
        let open: HashSet<PathBuf> = if replace {
            self.docs
                .values()
                .filter(|d| d.doc.is_modified())
                .filter_map(|d| d.doc.path.clone())
                .collect()
        } else {
            HashSet::new()
        };
        let outbox = self.jobs.outbox();
        std::thread::spawn(move || {
            let replaced = AtomicUsize::new(0);
            let outcome = settings.run(&cancel, |path| {
                let Ok(bytes) = std::fs::read(path) else {
                    return;
                };
                if file::is_binary(&bytes) {
                    return;
                }
                let encoding = encoding::detect(&bytes);
                let content = encoding.decode(&bytes);
                let hits = file::hits(&matcher, &content);
                if hits.is_empty() {
                    return;
                }
                if let Some(template) = &template {
                    let canonical = std::fs::canonicalize(path).map(super::files::dunce);
                    if canonical.is_ok_and(|p| open.contains(&p)) {
                        outbox.send(Message::Failed(t!(
                            "error.unsaved_skip",
                            file = path.display()
                        )));
                        return;
                    }
                    match replace_file(path, &matcher, encoding, &bytes, &content, template) {
                        Ok(count) => {
                            replaced.fetch_add(count, Ordering::Relaxed);
                        }
                        Err(error) => {
                            outbox.send(Message::Failed(t!(
                                "error.save",
                                file = path.display(),
                                error = error
                            )));
                            return;
                        }
                    }
                }
                let source = Source::File(path.to_owned());
                outbox.send(Message::Hits(search, FileHits { source, hits }));
            });
            let outcome = outcome
                .map(|()| replaced.load(Ordering::Relaxed))
                .map_err(|e| e.to_string());
            outbox.send(Message::SearchDone(search, outcome));
        });
        self.dialogs.find = None;
    }

    pub(super) fn finish_file_search(&mut self, search: u64, outcome: Result<usize, String>) {
        if search != self.results.search {
            return;
        }
        self.results.running = false;
        match outcome {
            Ok(0) => {}
            Ok(count) => self.toast(Tone::Success, t!("find.replaced", count = count)),
            Err(error) => self.toast(Tone::Error, error),
        }
    }

    pub fn step_result(&mut self, forward: bool) {
        let flat: Vec<(usize, usize)> = self
            .results
            .files
            .iter()
            .enumerate()
            .flat_map(|(f, file)| (0..file.hits.len()).map(move |h| (f, h)))
            .collect();
        if flat.is_empty() {
            return;
        }
        let at = self
            .results
            .selected
            .and_then(|s| flat.iter().position(|f| *f == s));
        let next = match (at, forward) {
            (None, true) => 0,
            (None, false) => flat.len() - 1,
            (Some(i), true) => (i + 1) % flat.len(),
            (Some(i), false) => (i + flat.len() - 1) % flat.len(),
        };
        self.open_result(flat[next]);
    }

    pub fn open_result(&mut self, at: (usize, usize)) {
        let Some(file) = self.results.files.get(at.0) else {
            return;
        };
        let Some(hit) = file.hits.get(at.1).cloned() else {
            return;
        };
        let id = match file.source.clone() {
            Source::File(path) => self.open_path(&path),
            Source::Document(id, _) => self.docs.contains_key(&id).then_some(id),
        };
        self.results.selected = Some(at);
        let Some(id) = id else { return };
        self.go_to(id, hit.line, 0);
        self.edit(|doc, pane| {
            let line = hit.line.min(doc.rope().len_lines() - 1);
            let start = text::line_start(doc.rope(), line);
            let end = text::line_end(doc.rope(), line);
            if let Some(range) = hit.ranges.first() {
                let chars = |bytes: usize| hit.text.get(..bytes).map_or(0, |s| s.chars().count());
                let selection = Selection::new(
                    (start + chars(range.start)).min(end),
                    (start + chars(range.end)).min(end),
                );
                doc.select(pane, selection.anchor, selection.head);
            }
        });
    }
}

fn replace_file(
    path: &Path,
    matcher: &Matcher,
    encoding: &'static encoding::TextEncoding,
    bytes: &[u8],
    content: &str,
    template: &str,
) -> Result<usize, String> {
    if encoding.encode(content).ok().as_deref() != Some(bytes) {
        return Err(t!("error.round_trip").into());
    }
    let edits = matcher.replace_all(content, 0..content.len(), template);
    let mut out = String::with_capacity(content.len());
    let mut last = 0;
    for (range, new) in &edits {
        out.push_str(&content[last..range.start]);
        out.push_str(new);
        last = range.end;
    }
    out.push_str(&content[last..]);
    let encoded = encoding.encode(&out).map_err(|e| e.to_string())?;
    file::write_atomic(path, &encoded).map_err(|e| e.to_string())?;
    Ok(edits.len())
}
