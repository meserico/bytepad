mod diff;

use bytepad_plugin::{
    Decorations, DocumentId, Editor, Error, Event, Plugin, Selection, Tone, Value, Widget, checked_value, register,
    selected_value,
};
use diff::{Hunk, Options, compare};

#[derive(Default)]
struct Compare {
    choices: Vec<DocumentId>,
    pair: Option<[DocumentId; 2]>,
    options: Options,
    hunks: Vec<Hunk>,
}

register!(Compare);

impl Plugin for Compare {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } => match id.as_str() {
                "compare" => self.ask(editor),
                "next" => self.step(editor, true),
                "previous" => self.step(editor, false),
                _ => self.clear(editor),
            },
            Event::Dialog { values, .. } => self.start(editor, &values),
            Event::TextChanged { document } if self.shows(document) => self.refresh(editor).map(|_| ()),
            Event::DocumentClosed { document } if self.shows(document) => self.clear(editor),
            _ => Ok(()),
        }
    }
}

impl Compare {
    fn shows(&self, document: DocumentId) -> bool {
        self.pair.is_some_and(|pair| pair.contains(&document))
    }

    fn ask(&mut self, editor: &Editor) -> Result<(), Error> {
        let documents = editor.documents()?;
        if documents.len() < 2 {
            return Err(editor.error("need_two"));
        }
        let active = editor.active()?;
        self.choices = documents.iter().map(|d| d.id).collect();
        let options: Vec<String> = documents.into_iter().map(|d| d.path.unwrap_or(d.title)).collect();
        let left = self.choices.iter().position(|id| *id == active).unwrap_or(0);
        let right = (left + 1) % options.len();
        let choice = |id: &str, selected| Widget::Choice {
            id: id.into(),
            label: editor.tr(id),
            options: options.clone(),
            selected,
        };
        let check = |id: &str, value| Widget::Checkbox {
            id: id.into(),
            label: editor.tr(id),
            value,
        };
        let widgets = vec![
            choice("left", left),
            choice("right", right),
            check("ignore_space", self.options.ignore_space),
            check("ignore_case", self.options.ignore_case),
        ];
        editor.show_dialog("compare", editor.tr("title"), editor.tr("run"), widgets)
    }

    fn start(&mut self, editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
        let pick = |id| self.choices.get(selected_value(values, id)).copied();
        let (Some(left), Some(right)) = (pick("left"), pick("right")) else {
            return Ok(());
        };
        if left == right {
            return Err(editor.error("need_two"));
        }
        self.clear(editor)?;
        self.pair = Some([left, right]);
        self.options = Options {
            ignore_space: checked_value(values, "ignore_space"),
            ignore_case: checked_value(values, "ignore_case"),
        };
        if self.refresh(editor)? == 0 {
            self.clear(editor)?;
            return editor.notify(editor.tr("equal"), Tone::Success);
        }
        editor.side_by_side(left, right)?;
        self.show(editor, 0)
    }

    fn refresh(&mut self, editor: &Editor) -> Result<usize, Error> {
        let Some([left, right]) = self.pair else { return Ok(0) };
        let (hunks, [a, b]) = compare(&editor.text(left)?, &editor.text(right)?, self.options);
        self.hunks = hunks;
        editor.decorate(left, a)?;
        editor.decorate(right, b)?;
        editor.set_status(editor.tr_with("status", &[("count", &self.hunks.len())]))?;
        Ok(self.hunks.len())
    }

    fn step(&mut self, editor: &Editor, forward: bool) -> Result<(), Error> {
        let Some([left, _]) = self.pair else {
            return self.ask(editor);
        };
        let active = editor.active()?;
        let caret = editor.selections(active)?.first().map_or(0, |s| s.caret);
        let line = editor.line_at(active, caret)?;
        let start = |hunk: &Hunk| {
            if active == left {
                hunk.left.start
            } else {
                hunk.right.start
            }
        };
        let found = if forward {
            self.hunks.iter().position(|hunk| start(hunk) > line)
        } else {
            self.hunks.iter().rposition(|hunk| start(hunk) < line)
        };
        found.map_or(Ok(()), |index| self.show(editor, index))
    }

    fn show(&self, editor: &Editor, index: usize) -> Result<(), Error> {
        let (Some([left, right]), Some(hunk)) = (self.pair, self.hunks.get(index)) else {
            return Ok(());
        };
        let active = editor.active()?;
        for (document, line) in [(left, hunk.left.start), (right, hunk.right.start)] {
            let at = editor.line_start(document, line)?;
            editor.set_selections(document, vec![Selection { anchor: at, caret: at }])?;
        }
        editor.activate(if active == right { right } else { left })
    }

    fn clear(&mut self, editor: &Editor) -> Result<(), Error> {
        self.hunks.clear();
        for document in self.pair.take().into_iter().flatten() {
            let _ = editor.decorate(document, Decorations::default());
        }
        editor.set_status("")
    }
}
