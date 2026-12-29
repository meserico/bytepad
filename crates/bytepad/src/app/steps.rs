use super::{App, Tone};
use crate::{
    command::{Action, Command},
    settings::{SavedMacro, Step},
};
use bytepad_core::{
    document::{Document, Pane},
    edit::{Deletion, MotionContext},
    selection::Selection,
    text,
};
use bytepad_i18n::t;
use eframe::egui;

pub fn add_caret(doc: &mut Document, pane: Pane, down: bool, tab_width: usize) {
    let selections = doc.selections(pane).clone();
    let edge = if down {
        selections.iter().last()
    } else {
        selections.iter().next()
    };
    let Some(edge) = edge else { return };
    let line = doc.rope().char_to_line(edge.head);
    let column = text::visual_column(doc.rope(), edge.head, tab_width);
    let Some(target) = line.checked_add_signed(if down { 1 } else { -1 }) else {
        return;
    };
    if target >= doc.rope().len_lines() {
        return;
    }
    let mut next = selections.clone();
    next.push(Selection::caret(text::position_at_column(
        doc.rope(),
        target,
        column,
        tab_width,
    )));
    doc.set_selections(pane, next);
}

const PAIRS: [(char, char); 6] = [
    ('(', ')'),
    ('[', ']'),
    ('{', '}'),
    ('"', '"'),
    ('\'', '\''),
    ('`', '`'),
];

impl App {
    pub fn perform(&mut self, ctx: &egui::Context, step: Step) {
        if self.recorder.active && !matches!(step, Step::Command(_)) {
            self.recorder.steps.push(step.clone());
        }
        match step {
            Step::Command(command) => self.run(ctx, command),
            Step::Type(typed) => self.type_text(&typed),
            Step::Paste(pasted) => {
                self.edit(|doc, pane| doc.paste(pane, &pasted));
            }
            Step::NewLine => {
                self.completion = None;
                let auto = self.settings.auto_indent;
                let indent = self.indent();
                self.edit(|doc, pane| doc.new_line(pane, auto, indent));
            }
            Step::Tab { back } => {
                let indent = self.indent();
                self.edit(|doc, pane| {
                    if back {
                        doc.shift_lines(pane, indent, false)
                    } else {
                        doc.indent(pane, indent)
                    }
                });
            }
            Step::Move { motion, extend } => {
                let page = self.pane().view.rows_visible.saturating_sub(1).max(1);
                let word_chars = self.settings.word_chars.clone();
                let tab_width = self.indent().width;
                self.edit(|doc, pane| {
                    let context = MotionContext {
                        extend,
                        page,
                        tab_width,
                        word_chars: &word_chars,
                    };
                    doc.move_carets(pane, motion, &context);
                });
                self.after_caret_move();
            }
            Step::Delete(kind) => self.delete(kind.into()),
            Step::Find { query, forward } => {
                self.find.set_query(query);
                self.find_step(forward);
            }
            Step::ReplaceAll { query, with } => {
                self.find.set_query(query);
                self.find.replacement = with;
                self.replace_all_current();
            }
        }
    }

    pub fn indent(&self) -> bytepad_core::edit::Indent {
        let language = self
            .current()
            .map(|d| d.doc.language.as_str())
            .unwrap_or_default();
        self.settings.indent_for(language)
    }

    fn type_text(&mut self, typed: &str) {
        let overtype = self.overtype;
        let auto_close = self.settings.auto_close;
        let read_only = self.current().is_some_and(|d| d.doc.is_read_only());
        if read_only {
            self.toast(Tone::Info, t!("toast.read_only"));
            return;
        }
        let mut chars = typed.chars();
        let single = chars.next().filter(|_| chars.next().is_none());
        self.edit(|doc, pane| {
            if overtype {
                return doc.overtype(pane, typed);
            }
            if let Some(c) = single.filter(|_| auto_close) {
                let next = doc.rope().get_char(doc.selections(pane).primary().head);
                let selection = doc.selections(pane);
                if !selection.is_multiple()
                    && selection.is_empty()
                    && next == Some(c)
                    && PAIRS.iter().any(|p| p.1 == c)
                {
                    let head = selection.primary().head + 1;
                    doc.set_caret(pane, head);
                    return true;
                }
                if let Some((open, close)) = PAIRS.iter().find(|p| p.0 == c) {
                    let head = selection.primary().head;
                    let previous = head.checked_sub(1).and_then(|at| doc.rope().get_char(at));
                    let quote = open == close;
                    let roomy = next.is_none_or(|n| n.is_whitespace() || ")]};,.:".contains(n));
                    let after_word =
                        previous.is_some_and(|p| p.is_alphanumeric() || p == c || p == '\\');
                    if !selection.is_empty() || roomy && !(quote && after_word) {
                        return doc.type_pair(pane, *open, *close);
                    }
                }
            }
            doc.insert(pane, typed)
        });
        self.after_typing(typed);
    }

    fn delete(&mut self, deletion: Deletion) {
        let word_chars = self.settings.word_chars.clone();
        let auto_close = self.settings.auto_close;
        self.edit(|doc, pane| {
            let selection = doc.selections(pane);
            let head = selection.primary().head;
            let around = head
                .checked_sub(1)
                .and_then(|at| Some((doc.rope().get_char(at)?, doc.rope().get_char(head)?)));
            let pair = deletion == Deletion::Backward
                && auto_close
                && selection.is_empty()
                && !selection.is_multiple()
                && around.is_some_and(|a| PAIRS.contains(&a));
            if pair {
                doc.delete_pair(pane)
            } else {
                doc.delete(pane, deletion, &word_chars)
            }
        });
        self.after_deletion();
    }

    pub fn toggle_recording(&mut self) {
        self.recorder.active = !self.recorder.active;
        if self.recorder.active {
            self.recorder.steps.clear();
        }
    }

    pub fn play(&mut self, ctx: &egui::Context, steps: &[Step], times: usize) {
        if self.recorder.active || steps.is_empty() {
            return;
        }
        if let Some(open) = self.current_mut() {
            open.doc.begin_group();
        }
        let id = self.current_id();
        for _ in 0..times {
            for step in steps {
                if matches!(
                    step,
                    Step::Command(Command::RunMacro(_) | Command::Action(Action::MacroPlay))
                ) {
                    continue;
                }
                self.perform(ctx, step.clone());
            }
        }
        if let Some(open) = id.and_then(|id| self.docs.get_mut(&id)) {
            open.doc.end_group();
        }
        self.completion = None;
    }

    pub fn play_to_end(&mut self, ctx: &egui::Context, steps: &[Step]) {
        const LIMIT: usize = 100_000;
        let state = |app: &Self| {
            app.current().map(|d| {
                let head = d.doc.selections(app.focused).primary().head;
                (
                    d.doc.len() - head.min(d.doc.len()),
                    d.doc.rope().len_lines() - 1 - d.doc.caret_line(app.focused),
                )
            })
        };
        for _ in 0..LIMIT {
            let before = state(self);
            self.play(ctx, steps, 1);
            let after = state(self);
            let finished = after.is_none_or(|(rest, _)| rest == 0);
            if finished || after >= before {
                break;
            }
        }
    }

    pub fn save_macro(&mut self, name: String) {
        let saved = SavedMacro {
            steps: self.recorder.steps.clone(),
            shortcut: None,
        };
        self.automation.macros.insert(name, saved);
        self.store_automation();
    }
}
