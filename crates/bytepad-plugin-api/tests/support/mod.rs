#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use bytepad_plugin_api::{
    BufferId, BufferInfo, CompletionList, EditorNotification, Encoding, Eol, HostCommand,
    IndicatorRun, Language, StatusField, TextPort, ViewId, ViewPort, WorkspacePort,
};

#[derive(Default)]
pub struct Document {
    pub info: BufferInfo,
    pub text: String,
    pub selections: Vec<(usize, usize)>,
    pub main: usize,
    pub undo: Vec<String>,
    pub redo: Vec<String>,
    pub markers: BTreeMap<usize, u32>,
    pub indicators: HashMap<u32, (Range<usize>, i32)>,
    pub folded: Vec<usize>,
}

#[derive(Default)]
pub struct FakeEditor {
    pub documents: Vec<Document>,
    pub active: usize,
    pub group: usize,
    pub clipboard: String,
    pub commands: Vec<HostCommand>,
    pub completion: Option<CompletionList>,
    pub call_tip: Option<(usize, String)>,
    pub status: Vec<(StatusField, String)>,
    pub saved: Vec<String>,
    pub notifications: Vec<EditorNotification>,
    pub first_line: usize,
    pub zoom: i32,
}

impl FakeEditor {
    pub fn new(path: &str, text: &str) -> Self {
        let mut editor = Self::default();
        editor.add(path, text);
        editor
    }

    pub fn add(&mut self, path: &str, text: &str) {
        self.documents.push(Document {
            info: BufferInfo {
                path: path.to_owned(),
                language: Language::from_name("rust").unwrap(),
                ..BufferInfo::default()
            },
            text: text.to_owned(),
            selections: vec![(0, 0)],
            ..Document::default()
        });
    }

    pub fn doc(&self) -> &Document {
        &self.documents[self.active]
    }

    pub fn doc_mut(&mut self) -> &mut Document {
        &mut self.documents[self.active]
    }

    fn line_starts(&self) -> Vec<usize> {
        let bytes = self.doc().text.as_bytes();
        let mut starts = vec![0];
        for (index, &byte) in bytes.iter().enumerate() {
            if byte == b'\n' || (byte == b'\r' && bytes.get(index + 1) != Some(&b'\n')) {
                starts.push(index + 1);
            }
        }
        starts
    }

    fn index_of(&self, id: BufferId) -> Option<usize> {
        let index = usize::try_from(id.0).ok()?.checked_sub(1)?;
        (index < self.documents.len()).then_some(index)
    }
}

impl TextPort for FakeEditor {
    fn length(&self, _: ViewId) -> usize {
        self.doc().text.len()
    }
    fn text(&self, _: ViewId, range: Range<usize>) -> String {
        self.doc().text[range].to_owned()
    }
    fn floor_boundary(&self, _: ViewId, position: usize) -> usize {
        self.doc().text.floor_char_boundary(position)
    }
    fn line_count(&self, _: ViewId) -> usize {
        self.line_starts().len()
    }
    fn line_from_position(&self, _: ViewId, position: usize) -> usize {
        self.line_starts()
            .partition_point(|&start| start <= position)
            - 1
    }
    fn position_from_line(&self, _: ViewId, line: usize) -> usize {
        self.line_starts()[line]
    }
    fn selections(&self, _: ViewId) -> Vec<(usize, usize)> {
        self.doc().selections.clone()
    }
    fn main_selection(&self, _: ViewId) -> usize {
        self.doc().main
    }
    fn set_selections(&mut self, _: ViewId, selections: Vec<(usize, usize)>, main: usize) {
        for &(anchor, caret) in &selections {
            assert!(self.doc().text.is_char_boundary(anchor));
            assert!(self.doc().text.is_char_boundary(caret));
        }
        assert!(main < selections.len());
        self.doc_mut().selections = selections;
        self.doc_mut().main = main;
    }
    fn replace(&mut self, _: ViewId, range: Range<usize>, text: &str) {
        let grouped = self.group > 0;
        let doc = self.doc_mut();
        if !grouped {
            doc.undo.push(doc.text.clone());
        }
        doc.redo.clear();
        doc.text.replace_range(range.clone(), text);
        doc.info.dirty = true;
        let map = |position: usize| {
            if position <= range.start {
                position
            } else if position >= range.end {
                position - range.len() + text.len()
            } else {
                range.start
            }
        };
        for selection in &mut doc.selections {
            *selection = (map(selection.0), map(selection.1));
        }
    }
    fn begin_undo(&mut self, _: ViewId) {
        if self.group == 0 {
            let doc = self.doc_mut();
            doc.undo.push(doc.text.clone());
        }
        self.group += 1;
    }
    fn end_undo(&mut self, _: ViewId) {
        self.group = self.group.saturating_sub(1);
    }
    fn undo(&mut self, _: ViewId) {
        let doc = self.doc_mut();
        if let Some(text) = doc.undo.pop() {
            doc.redo.push(std::mem::replace(&mut doc.text, text));
            doc.selections = vec![(0, 0)];
            doc.main = 0;
        }
    }
    fn redo(&mut self, _: ViewId) {
        let doc = self.doc_mut();
        if let Some(text) = doc.redo.pop() {
            doc.undo.push(std::mem::replace(&mut doc.text, text));
            doc.selections = vec![(0, 0)];
            doc.main = 0;
        }
    }
    fn can_undo(&self, _: ViewId) -> bool {
        !self.doc().undo.is_empty()
    }
    fn can_redo(&self, _: ViewId) -> bool {
        !self.doc().redo.is_empty()
    }
    fn read_only(&self, _: ViewId) -> bool {
        self.doc().info.read_only
    }
    fn set_read_only(&mut self, _: ViewId, read_only: bool) {
        self.doc_mut().info.read_only = read_only;
    }
    fn modified(&self, _: ViewId) -> bool {
        self.doc().info.dirty
    }
    fn set_save_point(&mut self, _: ViewId) {
        self.doc_mut().info.dirty = false;
    }
    fn eol(&self, _: ViewId) -> Eol {
        self.doc().info.eol
    }
    fn set_eol(&mut self, _: ViewId, eol: Eol) {
        self.doc_mut().info.eol = eol;
    }
    fn tab_width(&self, _: ViewId) -> usize {
        4
    }
    fn use_tabs(&self, _: ViewId) -> bool {
        false
    }
    fn clipboard(&mut self) -> Option<String> {
        Some(self.clipboard.clone())
    }
    fn set_clipboard(&mut self, text: String) {
        self.clipboard = text;
    }
}

impl ViewPort for FakeEditor {
    fn first_visible_line(&self, _: ViewId) -> usize {
        self.first_line
    }
    fn set_first_visible_line(&mut self, _: ViewId, line: usize) {
        self.first_line = line;
    }
    fn zoom(&self, _: ViewId) -> i32 {
        self.zoom
    }
    fn set_zoom(&mut self, _: ViewId, zoom: i32) {
        self.zoom = zoom;
    }
    fn markers(&self, _: ViewId, line: usize) -> u32 {
        self.doc().markers.get(&line).copied().unwrap_or(0)
    }
    fn set_markers(&mut self, _: ViewId, line: usize, mask: u32) {
        self.doc_mut().markers.insert(line, mask);
    }
    fn fill_indicator(&mut self, _: ViewId, id: u32, range: Range<usize>, value: i32) {
        self.doc_mut().indicators.insert(id, (range, value));
    }
    fn clear_indicator(&mut self, _: ViewId, id: u32, _: Range<usize>) {
        self.doc_mut().indicators.remove(&id);
    }
    fn indicator_run(&self, view: ViewId, id: u32, position: usize) -> Option<IndicatorRun> {
        let (range, value) = self.doc().indicators.get(&id)?.clone();
        Some(if position < range.start {
            IndicatorRun {
                range: 0..range.start,
                value: 0,
            }
        } else if position < range.end {
            IndicatorRun { range, value }
        } else {
            IndicatorRun {
                range: range.end..self.length(view),
                value: 0,
            }
        })
    }
    fn fold_level(&self, _: ViewId, line: usize) -> i64 {
        match line {
            0 => 0x2400,
            1 => 0x2401,
            2 => 0x402,
            _ => 0x400,
        }
    }
    fn fold_expanded(&self, _: ViewId, line: usize) -> bool {
        !self.doc().folded.contains(&line)
    }
    fn set_fold_expanded(&mut self, _: ViewId, line: usize, expanded: bool) {
        self.doc_mut().folded.retain(|&folded| folded != line);
        if !expanded {
            self.doc_mut().folded.push(line);
        }
    }
    fn show_completion(&mut self, _: ViewId, list: CompletionList) {
        self.completion = Some(list);
    }
    fn cancel_completion(&mut self, _: ViewId) {
        self.completion = None;
    }
    fn completion(&self, _: ViewId) -> Option<String> {
        self.completion.as_ref()?.items.first().cloned()
    }
    fn show_call_tip(&mut self, _: ViewId, position: usize, text: &str) {
        self.call_tip = Some((position, text.to_owned()));
    }
}

impl WorkspacePort for FakeEditor {
    fn active_view(&self) -> ViewId {
        ViewId::Main
    }
    fn active_buffer(&self) -> BufferId {
        BufferId(self.active as u64 + 1)
    }
    fn buffers(&self, view: ViewId) -> Vec<BufferId> {
        match view {
            ViewId::Main => (1..=self.documents.len() as u64).map(BufferId).collect(),
            ViewId::Second => Vec::new(),
        }
    }
    fn active_index(&self, view: ViewId) -> Option<usize> {
        (view == ViewId::Main).then_some(self.active)
    }
    fn buffer_info(&self, id: BufferId) -> Option<BufferInfo> {
        Some(self.documents[self.index_of(id)?].info.clone())
    }
    fn open(&mut self, path: &str) -> bool {
        self.add(path, "opened");
        self.active = self.documents.len() - 1;
        self.notifications
            .push(EditorNotification::FileOpened(self.active_buffer()));
        self.notifications
            .push(EditorNotification::BufferActivated(self.active_buffer()));
        true
    }
    fn activate(&mut self, _: ViewId, index: usize) -> bool {
        let valid = index < self.documents.len();
        if valid {
            self.active = index;
        }
        valid
    }
    fn save(&mut self, id: BufferId) -> bool {
        let Some(info) = self.buffer_info(id) else {
            return false;
        };
        self.saved.push(info.path);
        true
    }
    fn save_all(&mut self) -> bool {
        !self.documents.is_empty()
    }
    fn save_as(&mut self, _: BufferId, path: &str, _: bool) -> bool {
        self.saved.push(path.to_owned());
        true
    }
    fn reload(&mut self, id: BufferId, _: bool) -> bool {
        self.index_of(id).is_some()
    }
    fn set_language(&mut self, id: BufferId, language: Language) -> bool {
        let Some(index) = self.index_of(id) else {
            return false;
        };
        self.documents[index].info.language = language;
        true
    }
    fn set_encoding(&mut self, id: BufferId, encoding: Encoding) -> bool {
        let Some(index) = self.index_of(id) else {
            return false;
        };
        self.documents[index].info.encoding = encoding;
        true
    }
    fn run_command(&mut self, command: HostCommand) -> bool {
        self.commands.push(command);
        true
    }
    fn set_status(&mut self, field: StatusField, text: &str) {
        self.status.push((field, text.to_owned()));
    }
    fn session_files(&self, path: &str) -> Option<Vec<String>> {
        path.ends_with(".session")
            .then(|| self.documents.iter().map(|d| d.info.path.clone()).collect())
    }
    fn take_notifications(&mut self) -> Vec<EditorNotification> {
        std::mem::take(&mut self.notifications)
    }
}
