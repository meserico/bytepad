pub mod decorations;
pub mod highlight;
pub mod input;
pub mod layout;
pub mod line_map;
mod paint;
mod pointer;
mod scroll;
pub mod view;

use crate::settings::Settings;
use bytepad_core::{
    document::{DirtyLines, Document, Pane},
    edit::Indent,
    text,
};
use bytepad_syntax::{Language, LanguageRegistry};
use highlight::Highlighter;
use line_map::LineMap;
use std::{collections::BTreeMap, sync::Arc};

#[derive(PartialEq, Default)]
struct MapKey {
    revision: u64,
    wrap: Option<usize>,
    folded: Vec<usize>,
    hidden: Vec<(usize, usize)>,
    decorations: u64,
}

pub struct OpenDocument {
    pub doc: Document,
    pub syntax: Highlighter,
    maps: [LineMap; 2],
    keys: [MapKey; 2],
    pending: [Option<DirtyLines>; 2],
    pub indent: Option<Indent>,
    decorations: BTreeMap<String, decorations::Decorations>,
    decoration_version: u64,
}

impl OpenDocument {
    pub fn new(doc: Document, registry: &LanguageRegistry) -> Self {
        let mut open = Self {
            syntax: Highlighter::new(None, registry),
            doc,
            maps: [LineMap::identity(1), LineMap::identity(1)],
            keys: Default::default(),
            pending: [None; 2],
            indent: None,
            decorations: BTreeMap::new(),
            decoration_version: 0,
        };
        let language = open.doc.language.clone();
        open.set_language(&language, registry);
        open
    }

    pub fn set_language(&mut self, id: &str, registry: &LanguageRegistry) {
        let language = (!id.is_empty()).then(|| registry.get(id)).flatten();
        self.doc.language = language.as_ref().map(|l| l.id().to_owned()).unwrap_or_default();
        self.syntax = Highlighter::new(language, registry);
        self.syntax.sync(&mut self.doc);
        for pane in Pane::ALL {
            self.doc.view_mut(pane).folded.clear();
        }
        self.keys = Default::default();
    }

    pub fn language(&self) -> Option<&Arc<Language>> {
        self.syntax.language()
    }

    pub fn map(&self, pane: Pane) -> &LineMap {
        &self.maps[pane as usize]
    }

    fn map_mut(&mut self, pane: Pane) -> &mut LineMap {
        &mut self.maps[pane as usize]
    }

    pub fn sync(&mut self, pane: Pane, wrap: Option<usize>) {
        if let Some(dirty) = self.syntax.sync(&mut self.doc) {
            for pending in &mut self.pending {
                let merged = pending.map_or(dirty, |p| DirtyLines {
                    first: p.first.min(dirty.first),
                    untouched_tail: p.untouched_tail.min(dirty.untouched_tail),
                });
                *pending = Some(merged);
            }
        }
        let view = self.doc.view(pane);
        let key = MapKey {
            revision: self.doc.revision(),
            wrap,
            folded: view.folded.clone(),
            hidden: view.hidden.clone(),
            decorations: self.decoration_version,
        };
        if key == self.keys[pane as usize] {
            return;
        }
        let top = view.scroll.1;
        let old = &self.maps[pane as usize];
        let (top_line, top_offset) = old.line_at(top as usize);
        let dirty = self.pending[pane as usize].take();
        let map = match self.patch_map(pane, &key, dirty) {
            Some(map) => map,
            None => self.build_map(pane, wrap),
        };
        let folds_changed = key.folded != self.keys[pane as usize].folded;
        let wrap_changed = key.wrap != self.keys[pane as usize].wrap;
        if folds_changed || wrap_changed {
            let row = map.row_of(top_line) + top_offset.min(map.rows(top_line).saturating_sub(1));
            self.doc.view_mut(pane).scroll.1 = row as f64 + top.fract();
        }
        self.maps[pane as usize] = map;
        self.keys[pane as usize] = key;
    }

    fn patch_map(&mut self, pane: Pane, key: &MapKey, dirty: Option<DirtyLines>) -> Option<LineMap> {
        let columns = key.wrap?;
        let dirty = dirty?;
        let old = &self.keys[pane as usize];
        let plain = key.folded.is_empty() && key.hidden.is_empty() && old.folded.is_empty() && old.hidden.is_empty();
        if !plain || old.wrap != key.wrap || old.decorations != key.decorations || self.is_aligned() {
            return None;
        }
        let rope = self.doc.rope();
        let mut rows = std::mem::replace(&mut self.maps[pane as usize], LineMap::identity(1)).into_rows();
        let last = rope.len_lines() - dirty.untouched_tail;
        if rows.len() < dirty.first + dirty.untouched_tail || dirty.first > last {
            return None;
        }
        let changed = (dirty.first..last).map(|line| wrapped_rows(rope.line(line), columns));
        rows.splice(dirty.first..rows.len() - dirty.untouched_tail, changed);
        Some(LineMap::new(rows))
    }

    fn build_map(&mut self, pane: Pane, wrap: Option<usize>) -> LineMap {
        let lines = self.doc.rope().len_lines();
        let view = self.doc.view(pane);
        let aligned = self.is_aligned();
        if wrap.is_none() && view.folded.is_empty() && view.hidden.is_empty() && !aligned {
            return LineMap::identity(lines);
        }
        let rope = self.doc.rope();
        let mut rows: Vec<u32> = match wrap {
            Some(columns) => rope.lines().map(|line| wrapped_rows(line, columns)).collect(),
            None => vec![1; lines],
        };
        rows.resize(lines, 1);
        if aligned {
            for (line, count) in rows.iter_mut().enumerate() {
                *count += self.gap_after(line) as u32;
            }
        }
        for (start, end) in &view.hidden {
            let (first, last) = (rope.char_to_line(*start), rope.char_to_line(*end));
            rows[first..last.max(first + 1).min(lines)].fill(0);
        }
        for anchor in view.folded.clone() {
            let line = rope.char_to_line(anchor.min(rope.len_chars()));
            if let Some((from, to)) = self.syntax.fold_range(rope, line) {
                rows[from..to.min(lines)].fill(0);
            }
        }
        LineMap::new(rows).with_lead(self.lead())
    }

    pub fn text_rows(&self, pane: Pane, line: usize) -> usize {
        self.map(pane).rows(line).saturating_sub(self.gap_after(line)).max(1)
    }

    pub fn indent(&self, settings: &Settings) -> Indent {
        self.indent.unwrap_or_else(|| settings.indent_for(&self.doc.language))
    }

    pub fn is_folded(&self, pane: Pane, line: usize) -> bool {
        let rope = self.doc.rope();
        self.doc
            .view(pane)
            .folded
            .iter()
            .any(|at| rope.char_to_line((*at).min(rope.len_chars())) == line)
    }

    pub fn toggle_fold(&mut self, pane: Pane, line: usize) {
        self.set_fold(pane, line, !self.is_folded(pane, line));
    }

    pub fn set_fold(&mut self, pane: Pane, line: usize, fold: bool) {
        let rope = self.doc.rope();
        let len = rope.len_chars();
        let start = rope.line_to_char(line);
        let end = text::line_end(rope, line);
        let foldable = fold && self.syntax.fold_range(rope, line).is_some();
        let folded = &mut self.doc.view_mut(pane).folded;
        folded.retain(|at| !(start..=end).contains(&(*at).min(len)));
        if foldable {
            let index = folded.partition_point(|at| *at < start);
            folded.insert(index, start);
            self.move_caret_out_of_folds(pane, line);
        }
    }

    fn move_caret_out_of_folds(&mut self, pane: Pane, line: usize) {
        let Some((from, to)) = self.syntax.fold_range(self.doc.rope(), line) else {
            return;
        };
        if (from..to).contains(&self.doc.caret_line(pane)) {
            let end = text::line_end(self.doc.rope(), line);
            self.doc.set_caret(pane, end);
        }
    }

    pub fn fold_all(&mut self, pane: Pane, level: Option<usize>, fold: bool) {
        self.syntax.sync(&mut self.doc);
        let headers = self.syntax.fold_headers(self.doc.rope());
        let mut lines: Vec<usize> = headers
            .into_iter()
            .filter(|(_, depth)| level.is_none_or(|wanted| *depth == wanted))
            .map(|(line, _)| line)
            .collect();
        if level.is_none() && !fold {
            self.doc.view_mut(pane).folded.clear();
            return;
        }
        if !fold {
            for line in lines {
                self.set_fold(pane, line, false);
            }
            return;
        }
        let rope = self.doc.rope();
        let caret = self.doc.caret_line(pane);
        lines.retain(|line| self.syntax.fold_range(rope, *line).is_some());
        let outer = lines.iter().copied().find(|line| {
            self.syntax
                .fold_range(rope, *line)
                .is_some_and(|(a, b)| (a..b).contains(&caret))
        });
        let mut anchors: Vec<usize> = lines.iter().map(|line| rope.line_to_char(*line)).collect();
        let folded = &mut self.doc.view_mut(pane).folded;
        folded.append(&mut anchors);
        folded.sort_unstable();
        folded.dedup();
        if let Some(line) = outer {
            self.move_caret_out_of_folds(pane, line);
        }
    }

    pub fn reveal_line(&mut self, pane: Pane, line: usize) {
        self.sync(pane, self.keys[pane as usize].wrap);
        if self.map(pane).is_visible(line) {
            return;
        }
        let rope = self.doc.rope();
        let at = text::line_start(rope, line);
        let folded: Vec<usize> = self
            .doc
            .view(pane)
            .folded
            .iter()
            .copied()
            .filter(|anchor| {
                let header = rope.char_to_line((*anchor).min(rope.len_chars()));
                !self
                    .syntax
                    .fold_range(rope, header)
                    .is_some_and(|(from, to)| (from..to).contains(&line))
            })
            .collect();
        let view = self.doc.view_mut(pane);
        view.folded = folded;
        view.hidden.retain(|(start, end)| !(*start..*end).contains(&at));
        self.sync(pane, self.keys[pane as usize].wrap);
    }
}

fn wrapped_rows(line: bytepad_core::RopeSlice<'_>, columns: usize) -> u32 {
    text::content_len(line).div_ceil(columns.max(1)).max(1) as u32
}
