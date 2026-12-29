use crate::{
    encoding::{self, TextEncoding, Unencodable},
    history::{EditKind, History},
    selection::{Selection, Selections},
    text::{self, Eol},
    transaction::{Bias, Transaction},
};
use ropey::Rope;
use std::{
    ops::Range,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct DocumentId(pub u64);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Pane {
    #[default]
    Main,
    Second,
}

impl Pane {
    pub const ALL: [Self; 2] = [Self::Main, Self::Second];

    pub fn other(self) -> Self {
        match self {
            Self::Main => Self::Second,
            Self::Second => Self::Main,
        }
    }
}

pub const MARK_STYLES: usize = 5;

#[derive(Clone, Debug, Default)]
pub struct ViewState {
    pub selections: Selections,
    pub scroll: (f32, f64),
    pub folded: Vec<usize>,
    pub hidden: Vec<(usize, usize)>,
    pub goals: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DiskStamp {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

impl DiskStamp {
    pub fn read(path: &Path) -> std::io::Result<Self> {
        let meta = std::fs::metadata(path)?;
        Ok(Self {
            modified: meta.modified().ok(),
            len: meta.len(),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineChange {
    Unsaved,
    Saved,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DirtyLines {
    pub first: usize,
    pub untouched_tail: usize,
}

#[derive(Debug)]
pub struct Document {
    id: DocumentId,
    rope: Rope,
    history: History,
    views: [ViewState; 2],
    bookmarks: Vec<usize>,
    marks: [Vec<Range<usize>>; MARK_STYLES],
    unsaved_lines: Vec<usize>,
    saved_lines: Vec<usize>,
    revision: u64,
    dirty: Option<DirtyLines>,
    journal: Option<Vec<Transaction>>,
    pub path: Option<PathBuf>,
    pub title: String,
    pub encoding: &'static TextEncoding,
    pub eol: Eol,
    pub language: String,
    pub user_read_only: bool,
    pub file_read_only: bool,
    pub stamp: Option<DiskStamp>,
    pub color: Option<u8>,
    pub pinned: bool,
    pub monitoring: bool,
}

impl Document {
    pub fn new(id: DocumentId, title: impl Into<String>) -> Self {
        Self {
            id,
            rope: Rope::new(),
            history: History::default(),
            views: Default::default(),
            bookmarks: Vec::new(),
            marks: Default::default(),
            unsaved_lines: Vec::new(),
            saved_lines: Vec::new(),
            revision: 0,
            dirty: Some(DirtyLines::default()),
            journal: None,
            path: None,
            title: title.into(),
            encoding: &encoding::UTF_8,
            eol: Eol::native(),
            language: String::new(),
            user_read_only: false,
            file_read_only: false,
            stamp: None,
            color: None,
            pinned: false,
            monitoring: false,
        }
    }

    pub fn from_bytes(
        id: DocumentId,
        title: impl Into<String>,
        bytes: &[u8],
        encoding: Option<&'static TextEncoding>,
    ) -> Self {
        let mut document = Self::new(id, title);
        document.load(bytes, encoding);
        document
    }

    fn load(&mut self, bytes: &[u8], encoding: Option<&'static TextEncoding>) {
        self.encoding = encoding.unwrap_or_else(|| encoding::detect(bytes));
        let text = self.encoding.decode(bytes);
        self.eol = Eol::detect(&text).unwrap_or(self.eol);
        self.rope = Rope::from_str(&text);
        self.history = History::default();
        self.bookmarks.clear();
        self.marks = Default::default();
        self.clear_change_history();
        self.touch(0, 0);
        let len = self.rope.len_chars();
        for view in &mut self.views {
            view.selections = view.selections.clamped(len);
            view.folded.clear();
            view.hidden.clear();
        }
    }

    pub fn reload(&mut self, bytes: &[u8], encoding: Option<&'static TextEncoding>) {
        let encoding = encoding.unwrap_or(self.encoding);
        let lines: Vec<usize> = self.bookmarked_lines().collect();
        self.load(bytes, Some(encoding));
        for line in lines {
            if line < self.rope.len_lines() {
                self.toggle_bookmark(line);
            }
        }
    }

    pub fn append_from_disk(&mut self, text: &str) {
        let end = self.rope.len_chars();
        self.rope.insert(end, text);
        self.history.clear();
        self.touch(self.rope.char_to_line(end), 0);
    }

    pub fn encode(&self) -> Result<Vec<u8>, Unencodable> {
        self.encoding.encode(&self.text())
    }

    pub fn encode_lossy(&self) -> Vec<u8> {
        self.encoding.encode_lossy(&self.text()).0
    }

    pub fn id(&self) -> DocumentId {
        self.id
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    pub fn text(&self) -> std::borrow::Cow<'_, str> {
        self.rope.slice(..).into()
    }

    pub fn slice(&self, range: Range<usize>) -> String {
        let len = self.rope.len_chars();
        let start = range.start.min(len);
        self.rope
            .slice(start..range.end.clamp(start, len))
            .to_string()
    }

    pub fn len(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn is_empty(&self) -> bool {
        self.rope.len_chars() == 0
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn take_dirty_lines(&mut self) -> Option<DirtyLines> {
        self.dirty.take()
    }

    pub fn enable_journal(&mut self, enabled: bool) {
        if enabled != self.journal.is_some() {
            self.journal = enabled.then(Vec::new);
        }
    }

    pub fn take_journal(&mut self) -> Vec<Transaction> {
        self.journal
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    pub fn is_modified(&self) -> bool {
        !self.history.is_saved()
    }

    pub fn is_read_only(&self) -> bool {
        self.user_read_only || self.file_read_only || self.monitoring
    }

    pub fn is_pristine(&self) -> bool {
        self.path.is_none() && self.is_empty() && !self.is_modified()
    }

    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
        self.saved_lines.append(&mut self.unsaved_lines);
        self.saved_lines.sort_unstable();
        self.saved_lines.dedup();
    }

    pub fn mark_unsaved(&mut self) {
        self.history.mark_unsaved();
    }

    pub fn view(&self, pane: Pane) -> &ViewState {
        &self.views[pane as usize]
    }

    pub fn view_mut(&mut self, pane: Pane) -> &mut ViewState {
        &mut self.views[pane as usize]
    }

    pub fn copy_view(&mut self, from: Pane) {
        self.views[from.other() as usize] = self.views[from as usize].clone();
    }

    pub fn selections(&self, pane: Pane) -> &Selections {
        &self.views[pane as usize].selections
    }

    pub fn set_selections(&mut self, pane: Pane, selections: Selections) {
        let clamped = selections.clamped(self.rope.len_chars());
        if self.views[pane as usize].selections != clamped {
            self.views[pane as usize].selections = clamped;
            self.views[pane as usize].goals.clear();
            self.history.seal();
        }
    }

    pub fn set_caret(&mut self, pane: Pane, position: usize) {
        self.set_selections(pane, Selections::caret(position));
    }

    pub fn select(&mut self, pane: Pane, anchor: usize, head: usize) {
        self.set_selections(pane, Selections::single(Selection::new(anchor, head)));
    }

    pub fn selected_text(&self, pane: Pane) -> String {
        self.selections(pane)
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| self.slice(s.range()))
            .collect::<Vec<_>>()
            .join(self.eol.as_str())
    }

    pub fn apply(
        &mut self,
        pane: Pane,
        tx: Transaction,
        after: Option<Selections>,
        kind: EditKind,
    ) -> bool {
        if tx.is_empty() || self.is_read_only() {
            return false;
        }
        let before = self.views[pane as usize].selections.clone();
        self.commit(&tx);
        let after = after
            .unwrap_or_else(|| before.mapped(&tx, Bias::After))
            .clamped(self.rope.len_chars());
        self.views[pane as usize].selections = after.clone();
        let other = &mut self.views[pane.other() as usize];
        other.selections = other.selections.mapped(&tx, Bias::Before);
        self.history.record(tx, before, after, kind);
        true
    }

    fn commit(&mut self, tx: &Transaction) {
        let Some(first) = tx.changes().first() else {
            return;
        };
        let first = self.rope.char_to_line(first.start());
        tx.apply(&mut self.rope);
        for view in &mut self.views {
            view.goals.clear();
            tx.map_sorted(&mut view.folded, Bias::After);
            for (start, end) in &mut view.hidden {
                *start = tx.map(*start, Bias::After);
                *end = tx.map(*end, Bias::Before);
            }
            view.hidden.retain(|(start, end)| start < end);
        }
        for anchors in [
            &mut self.bookmarks,
            &mut self.unsaved_lines,
            &mut self.saved_lines,
        ] {
            tx.map_sorted(anchors, Bias::After);
        }
        for marks in &mut self.marks {
            for mark in marks.iter_mut() {
                *mark = tx.map(mark.start, Bias::After)..tx.map(mark.end, Bias::Before);
            }
            marks.retain(|m| m.start < m.end);
        }
        let mut touched = Vec::new();
        for (start, end) in tx.touched_ranges() {
            let lines = self.rope.char_to_line(start)..=self.rope.char_to_line(end);
            touched.extend(lines.map(|line| self.rope.line_to_char(line)));
        }
        let last = tx
            .touched_ranges()
            .last()
            .map_or(0, |(_, end)| self.rope.char_to_line(end));
        self.touch(first, self.rope.len_lines() - 1 - last);
        self.unsaved_lines.extend(touched);
        self.unsaved_lines.sort_unstable();
        self.unsaved_lines.dedup();
        if let Some(journal) = &mut self.journal {
            journal.push(tx.clone());
        }
    }

    fn touch(&mut self, first: usize, untouched_tail: usize) {
        self.revision += 1;
        let dirty = self.dirty.get_or_insert(DirtyLines {
            first,
            untouched_tail,
        });
        dirty.first = dirty.first.min(first);
        dirty.untouched_tail = dirty.untouched_tail.min(untouched_tail);
    }

    pub fn begin_group(&mut self) {
        self.history.begin_group();
    }

    pub fn end_group(&mut self) {
        self.history.end_group();
    }

    pub fn seal_undo(&mut self) {
        self.history.seal();
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo() && !self.is_read_only()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo() && !self.is_read_only()
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn undo(&mut self, pane: Pane) -> bool {
        self.travel(pane, |history| {
            history.undo().map(|step| {
                let inverted = step
                    .transactions
                    .iter()
                    .rev()
                    .map(Transaction::invert)
                    .collect();
                (inverted, step.before.clone())
            })
        })
    }

    pub fn redo(&mut self, pane: Pane) -> bool {
        self.travel(pane, |history| {
            history
                .redo()
                .map(|step| (step.transactions.clone(), step.after.clone()))
        })
    }

    fn travel(
        &mut self,
        pane: Pane,
        step: impl FnOnce(&mut History) -> Option<(Vec<Transaction>, Selections)>,
    ) -> bool {
        if self.is_read_only() {
            return false;
        }
        let Some((transactions, selections)) = step(&mut self.history) else {
            return false;
        };
        for tx in &transactions {
            self.commit(tx);
            let other = &mut self.views[pane.other() as usize];
            other.selections = other.selections.mapped(tx, Bias::Before);
        }
        self.views[pane as usize].selections = selections.clamped(self.rope.len_chars());
        true
    }

    pub fn caret_line(&self, pane: Pane) -> usize {
        let head = self.selections(pane).primary().head;
        self.rope.char_to_line(head.min(self.rope.len_chars()))
    }

    fn lines_of<'a>(&'a self, anchors: &'a [usize]) -> impl Iterator<Item = usize> + 'a {
        let mut last = None;
        anchors.iter().filter_map(move |at| {
            let line = self.rope.char_to_line((*at).min(self.rope.len_chars()));
            (last.replace(line) != Some(line)).then_some(line)
        })
    }

    fn anchored(&self, anchors: &[usize], line: usize) -> bool {
        let start = text::line_start(&self.rope, line);
        let end = text::line_end(&self.rope, line);
        let index = anchors.partition_point(|a| *a < start);
        anchors.get(index).is_some_and(|a| *a <= end)
    }

    pub fn bookmarked_lines(&self) -> impl Iterator<Item = usize> + '_ {
        self.lines_of(&self.bookmarks)
    }

    pub fn is_bookmarked(&self, line: usize) -> bool {
        self.anchored(&self.bookmarks, line)
    }

    pub fn toggle_bookmark(&mut self, line: usize) {
        let start = text::line_start(&self.rope, line);
        let end = text::line_end(&self.rope, line);
        let before = self.bookmarks.len();
        self.bookmarks.retain(|a| !(start..=end).contains(a));
        if self.bookmarks.len() == before {
            self.set_bookmark(line);
        }
    }

    pub fn set_bookmark(&mut self, line: usize) {
        if !self.is_bookmarked(line) {
            let start = text::line_start(&self.rope, line);
            let index = self.bookmarks.partition_point(|a| *a < start);
            self.bookmarks.insert(index, start);
        }
    }

    pub fn clear_bookmarks(&mut self) {
        self.bookmarks.clear();
    }

    pub fn invert_bookmarks(&mut self) {
        self.bookmarks = (0..self.rope.len_lines())
            .filter(|line| !self.is_bookmarked(*line))
            .map(|line| self.rope.line_to_char(line))
            .collect();
    }

    pub fn adjacent_line(
        lines: impl Iterator<Item = usize>,
        from: usize,
        forward: bool,
    ) -> Option<usize> {
        let lines: Vec<usize> = lines.collect();
        if forward {
            lines.iter().find(|l| **l > from).or(lines.first()).copied()
        } else {
            lines
                .iter()
                .rev()
                .find(|l| **l < from)
                .or(lines.last())
                .copied()
        }
    }

    pub fn line_change(&self, line: usize) -> Option<LineChange> {
        if self.anchored(&self.unsaved_lines, line) {
            Some(LineChange::Unsaved)
        } else if self.anchored(&self.saved_lines, line) {
            Some(LineChange::Saved)
        } else {
            None
        }
    }

    pub fn changed_lines(&self) -> Vec<usize> {
        let mut lines: Vec<usize> = self
            .lines_of(&self.unsaved_lines)
            .chain(self.lines_of(&self.saved_lines))
            .collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    pub fn clear_change_history(&mut self) {
        self.unsaved_lines.clear();
        self.saved_lines.clear();
    }

    pub fn marks(&self, style: usize) -> &[Range<usize>] {
        &self.marks[style]
    }

    pub fn add_marks(&mut self, style: usize, ranges: impl IntoIterator<Item = Range<usize>>) {
        let marks = &mut self.marks[style];
        marks.extend(ranges.into_iter().filter(|r| !r.is_empty()));
        marks.sort_by_key(|r| (r.start, r.end));
        marks.dedup();
    }

    pub fn clear_marks(&mut self, style: Option<usize>) {
        match style {
            Some(style) => self.marks[style].clear(),
            None => self.marks = Default::default(),
        }
    }

    pub fn set_eol(&mut self, pane: Pane, eol: Eol) {
        self.eol = eol;
        let text = self.text();
        let converted = eol.convert(&text);
        if *text == converted {
            return;
        }
        let selections = self.selections(pane).clone();
        let to_line_column = |at: usize| {
            let line = self.rope.char_to_line(at);
            (line, at - self.rope.line_to_char(line))
        };
        let target = Rope::from_str(&converted);
        let after = selections.transform(|s| {
            let [anchor, head] = [s.anchor, s.head].map(|at| {
                let (line, column) = to_line_column(at);
                (text::line_start(&target, line) + column).min(text::line_end(&target, line))
            });
            Selection::new(anchor, head)
        });
        let mut edits = Vec::new();
        for line in 0..self.rope.len_lines().saturating_sub(1) {
            edits.push((
                text::line_end(&self.rope, line),
                self.rope.line_to_char(line + 1),
                eol.as_str(),
            ));
        }
        let tx = Transaction::replace_all(&self.rope, edits);
        self.apply(pane, tx, Some(after), EditKind::Other);
    }
}
