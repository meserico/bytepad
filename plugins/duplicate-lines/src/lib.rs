mod lines;

use bytepad_plugin::{
    Decorations, DocumentId, Edit, Editor, Error, Event, LineTone, Plugin, Selection, Value, Widget, register,
};
use lines::{Options, count, cut, keep, repeated, split};
use std::ops::Range;

const PANEL: &str = "lines";
const MAX_ROWS: usize = 5000;
const LIVE_COST: u64 = 800_000_000;
const COMMAND_COST: u64 = 4_000_000_000;
const COST_PER_BYTE: u64 = 60;
const COST_PER_LINE: u64 = 3300;

#[derive(Default)]
struct DuplicateLines {
    ready: bool,
    visible: bool,
    options: Options,
    document: Option<DocumentId>,
    places: Vec<Vec<Range<usize>>>,
}

register!(DuplicateLines);

impl Plugin for DuplicateLines {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        if !std::mem::replace(&mut self.ready, true) {
            self.options.ignore_case = editor.load_data("ignore_case")?.is_some();
            self.options.ignore_space = editor.load_data("ignore_space")?.is_some();
        }
        match event {
            Event::Command { id } => match id.as_str() {
                "keep-repeated" => self.reduce(editor, true),
                "keep-unique" => self.reduce(editor, false),
                "count" => self.count(editor),
                _ if self.visible => {
                    self.visible = false;
                    self.undecorate(editor);
                    editor.hide_panel(PANEL)
                }
                _ => self.show(editor),
            },
            Event::Panel { widget, value, .. } => match (widget.as_str(), value) {
                ("ignore_case", Value::Checked(on)) => {
                    self.options.ignore_case = on;
                    editor.store_data("ignore_case", on.then(|| "1".into()))?;
                    self.show(editor)
                }
                ("ignore_space", Value::Checked(on)) => {
                    self.options.ignore_space = on;
                    editor.store_data("ignore_space", on.then(|| "1".into()))?;
                    self.show(editor)
                }
                (_, Value::Selected(row)) => self.next(editor, row),
                _ => Ok(()),
            },
            Event::TextChanged { document } if self.visible && self.document == Some(document) => self.show(editor),
            Event::DocumentActivated { document } if self.visible && self.document != Some(document) => {
                self.show(editor)
            }
            Event::DocumentClosed { document } if self.document == Some(document) => {
                self.document = None;
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

fn scopes(editor: &Editor, document: DocumentId, text: &str) -> Result<Vec<Range<usize>>, Error> {
    let mut scopes: Vec<Range<usize>> = Vec::new();
    for selection in editor.selections(document)?.iter().filter(|s| !s.is_empty()) {
        let range = selection.range();
        let Some(chosen) = text.get(range.clone()) else {
            continue;
        };
        let start = text[..range.start].rfind(['\n', '\r']).map_or(0, |at| at + 1);
        let end = match chosen.ends_with(['\n', '\r']) {
            true => range.end,
            false => text[range.end..]
                .find(['\n', '\r'])
                .map_or(text.len(), |at| range.end + at),
        };
        match scopes.last_mut() {
            Some(last) if start <= last.end => last.end = end.max(last.end),
            _ => scopes.push(start..end),
        }
    }
    if scopes.is_empty() {
        scopes.push(0..text.len());
    }
    Ok(scopes)
}

fn is_large(text: &str, weight: u64, budget: u64) -> bool {
    let bytes = text.len() as u64 * COST_PER_BYTE;
    bytes > budget || {
        let lines = text.bytes().filter(|b| matches!(b, b'\n' | b'\r')).count() as u64;
        bytes + lines * COST_PER_LINE * weight > budget
    }
}

impl DuplicateLines {
    fn undecorate(&mut self, editor: &Editor) {
        if let Some(document) = self.document.take() {
            let _ = editor.decorate(document, Decorations::default());
        }
    }

    fn reduce(&mut self, editor: &Editor, wants_repeated: bool) -> Result<(), Error> {
        let document = editor.active()?;
        let text = editor.text(document)?;
        if is_large(&text, 1, COMMAND_COST) {
            return Err(editor.error("too_large"));
        }
        let mut edits = Vec::new();
        for range in scopes(editor, document, &text)? {
            let new = keep(&text[range.clone()], self.options, wants_repeated);
            if new != text[range.clone()] {
                edits.push(Edit { range, text: new });
            }
        }
        if !edits.is_empty() {
            editor.edit(document, edits)?;
        }
        if self.visible { self.show(editor) } else { Ok(()) }
    }

    fn count(&self, editor: &Editor) -> Result<(), Error> {
        let document = editor.active()?;
        let text = editor.text(document)?;
        if is_large(&text, 1, COMMAND_COST) {
            return Err(editor.error("too_large"));
        }
        let chosen: Vec<&str> = scopes(editor, document, &text)?
            .into_iter()
            .map(|range| &text[range])
            .collect();
        let new = editor.new_document(count(&chosen.join("\n"), self.options), "text")?;
        editor.set_selections(new, vec![Selection::default()])
    }

    fn next(&self, editor: &Editor, row: usize) -> Result<(), Error> {
        let (Some(document), Some(places)) = (self.document, self.places.get(row)) else {
            return Ok(());
        };
        editor.activate(document)?;
        let caret = editor.selections(document)?.first().map_or(0, |s| s.range().start);
        let at_first = editor.selections(document)?.first().is_none_or(Selection::is_empty);
        let after = |range: &&Range<usize>| range.start > caret || at_first && range.start == caret;
        let Some(range) = places.iter().find(after).or(places.first()) else {
            return Ok(());
        };
        let selection = Selection {
            anchor: range.start,
            caret: range.end,
        };
        editor.set_selections(document, vec![selection])
    }

    fn show(&mut self, editor: &Editor) -> Result<(), Error> {
        let document = editor.active()?;
        if self.document != Some(document) {
            self.undecorate(editor);
        }
        let text = editor.text(document)?;
        let large = is_large(&text, 2, LIVE_COST);
        let lines = if large { Vec::new() } else { split(&text) };
        let groups = repeated(&text, &lines, self.options);
        let marked = groups.iter().flat_map(|group| &group.lines);
        let decorations = Decorations {
            lines: marked.map(|line| (*line, LineTone::Changed)).collect(),
            ..Decorations::default()
        };
        editor.decorate(document, decorations)?;
        let shown = &groups[..groups.len().min(MAX_ROWS)];
        let rows = shown.iter().map(|group| {
            let line = text[lines[group.lines[0]].range.clone()].trim();
            vec![group.lines.len().to_string(), cut(line, 300).to_owned()]
        });
        let check = |id: &str, value| Widget::Checkbox {
            id: id.into(),
            label: editor.tr(id),
            value,
        };
        let widgets = vec![
            check("ignore_case", self.options.ignore_case),
            check("ignore_space", self.options.ignore_space),
            Widget::Label(if large {
                editor.tr("too_large")
            } else {
                editor.tr_with("summary", &[("count", &groups.len())])
            }),
            Widget::Table {
                id: "groups".into(),
                columns: vec![editor.tr("times"), editor.tr("line")],
                rows: rows.collect(),
            },
        ];
        editor.show_panel(PANEL, editor.tr("title"), widgets)?;
        let places = |group: &lines::Group| group.lines.iter().map(|line| lines[*line].range.clone()).collect();
        self.places = shown.iter().map(places).collect();
        self.document = Some(document);
        self.visible = true;
        Ok(())
    }
}
