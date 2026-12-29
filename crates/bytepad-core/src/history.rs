use crate::{selection::Selections, transaction::Transaction};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditKind {
    Typing,
    Deleting,
    Other,
}

#[derive(Clone, Debug)]
pub struct Step {
    pub transactions: Vec<Transaction>,
    pub before: Selections,
    pub after: Selections,
    kind: EditKind,
    id: u64,
}

const DEFAULT_BUDGET: usize = 64 * 1024 * 1024;

#[derive(Debug)]
pub struct History {
    undo: std::collections::VecDeque<Step>,
    redo: Vec<Step>,
    next_id: u64,
    saved_id: Option<u64>,
    sealed: bool,
    group_depth: usize,
    group_open: bool,
    weight: usize,
    budget: usize,
}

impl Default for History {
    fn default() -> Self {
        Self {
            undo: Default::default(),
            redo: Vec::new(),
            next_id: 1,
            saved_id: Some(0),
            sealed: true,
            group_depth: 0,
            group_open: false,
            weight: 0,
            budget: DEFAULT_BUDGET,
        }
    }
}

impl History {
    pub fn record(
        &mut self,
        tx: Transaction,
        before: Selections,
        after: Selections,
        kind: EditKind,
    ) {
        self.redo.clear();
        self.weight += tx.weight();
        let breaks_run = tx
            .changes()
            .iter()
            .any(|c| c.inserted().contains(['\n', '\r']));
        let grouped = self.group_depth > 0 && self.group_open;
        let saved = self.saved_id == Some(self.current_id());
        let continues = !self.sealed && !saved && kind != EditKind::Other;
        match self.undo.back_mut() {
            Some(step) if grouped || (continues && step.kind == kind) => {
                step.transactions.push(tx);
                step.after = after;
            }
            _ => {
                self.undo.push_back(Step {
                    transactions: vec![tx],
                    before,
                    after,
                    kind,
                    id: self.next_id,
                });
                self.next_id += 1;
            }
        }
        self.group_open = self.group_depth > 0;
        self.sealed = kind == EditKind::Other || breaks_run;
        while self.weight > self.budget && self.undo.len() > 1 {
            if let Some(step) = self.undo.pop_front() {
                self.weight -= step
                    .transactions
                    .iter()
                    .map(Transaction::weight)
                    .sum::<usize>();
            }
        }
    }

    pub fn seal(&mut self) {
        self.sealed = true;
    }

    pub fn begin_group(&mut self) {
        self.group_depth += 1;
    }

    pub fn end_group(&mut self) {
        self.group_depth = self.group_depth.saturating_sub(1);
        if self.group_depth == 0 {
            self.group_open = false;
            self.sealed = true;
        }
    }

    pub fn undo(&mut self) -> Option<&Step> {
        let step = self.undo.pop_back()?;
        self.sealed = true;
        self.redo.push(step);
        self.redo.last()
    }

    pub fn redo(&mut self) -> Option<&Step> {
        let step = self.redo.pop()?;
        self.sealed = true;
        self.undo.push_back(step);
        self.undo.back()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn mark_saved(&mut self) {
        self.saved_id = Some(self.current_id());
        self.sealed = true;
    }

    pub fn mark_unsaved(&mut self) {
        self.saved_id = None;
    }

    pub fn is_saved(&self) -> bool {
        self.saved_id == Some(self.current_id())
    }

    pub fn clear(&mut self) {
        let saved = self.is_saved();
        self.undo.clear();
        self.redo.clear();
        self.weight = 0;
        self.saved_id = saved.then_some(self.current_id());
    }

    fn current_id(&self) -> u64 {
        self.undo.back().map_or(0, |s| s.id)
    }
}
