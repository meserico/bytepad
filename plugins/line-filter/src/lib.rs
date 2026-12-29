mod filter;
#[allow(dead_code)]
use bytepad_plugin::helpers as shared;

use bytepad_plugin::{DocumentId, Edit, Editor, Error, Event, Plugin, Selection, Tone, Value, Widget, register};
use filter::{Filter, Spec, invert, removals};
use shared::{Form, byte_range, fits, line_range, split_lines};
use std::ops::Range;

const STATE: &str = "options";
const PANEL: &str = "lines";
const MAX_ROWS: usize = 5000;

#[derive(Default)]
struct LineFilter {
    listed: Option<(DocumentId, Form)>,
    rows: Vec<usize>,
}

register!(LineFilter);

impl Plugin for LineFilter {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } => match id.as_str() {
                "filter" => ask(editor),
                "again" => {
                    let form = Form::load(editor, STATE);
                    if form.is_empty() {
                        ask(editor)
                    } else {
                        self.apply(editor, form)
                    }
                }
                _ => self.close(editor),
            },
            Event::Dialog { values, .. } => {
                let form = Form(values);
                form.store(editor, STATE)?;
                self.apply(editor, form)
            }
            Event::Panel {
                value: Value::Selected(row),
                ..
            } => self.visit(editor, row),
            Event::TextChanged { document } if self.shows(document) => self.list(editor),
            Event::DocumentClosed { document } if self.shows(document) => self.close(editor),
            _ => Ok(()),
        }
    }
}

fn ask(editor: &Editor) -> Result<(), Error> {
    let mut form = Form::load(editor, STATE);
    let document = editor.active()?;
    if let [selection] = editor.selections(document)?[..]
        && !selection.is_empty()
        && selection.range().len() < 1000
    {
        let text = editor.slice(document, selection.range())?;
        if !text.contains(['\n', '\r']) {
            form.0.retain(|(id, _)| id != "terms");
            form.0.push(("terms".into(), Value::Text(text)));
        }
    }
    let actions = vec![
        editor.tr("keep"),
        editor.tr("remove"),
        editor.tr("extract"),
        editor.tr("list"),
        editor.tr("bookmark"),
    ];
    let which = vec![editor.tr("containing"), editor.tr("missing")];
    let combine = vec![editor.tr("any"), editor.tr("all")];
    let widgets = vec![
        form.choice("action", editor.tr("action"), actions, 0),
        form.choice("which", editor.tr("which"), which, 0),
        Widget::TextArea {
            id: "terms".into(),
            label: editor.tr("terms"),
            value: form.text("terms", ""),
        },
        form.choice("combine", editor.tr("combine"), combine, 0),
        form.checkbox("match_case", editor.tr("match_case"), false),
        form.checkbox("whole_word", editor.tr("whole_word"), false),
        form.checkbox("regex", editor.tr("regex"), false),
        form.input("before", editor.tr("before"), "0"),
        form.input("after", editor.tr("after"), "0"),
    ];
    editor.show_dialog("filter", editor.tr("name"), editor.tr("run"), widgets)
}

fn build(editor: &Editor, form: &Form) -> Result<Filter, Error> {
    let spec = Spec {
        terms: form.text("terms", "").lines().map(str::to_owned).collect(),
        all: form.selected("combine", 0) == 1,
        missing: form.selected("which", 0) == 1,
        match_case: form.checked("match_case", false),
        whole_word: form.checked("whole_word", false),
        regex: form.checked("regex", false),
        before: form.number("before", 0),
        after: form.number("after", 0),
    };
    let filter = Filter::new(&spec).map_err(|text| Error(editor.tr_with("bad_pattern", &[("text", &text)])))?;
    if filter.is_empty() {
        return Err(editor.error("no_terms"));
    }
    Ok(filter)
}

fn scope(editor: &Editor, document: DocumentId) -> Result<Vec<Range<usize>>, Error> {
    let mut blocks: Vec<Range<usize>> = Vec::new();
    for selection in editor.selections(document)? {
        let lines = line_range(editor, document, selection.range())?;
        if lines.len() < 2 {
            continue;
        }
        match blocks.last_mut() {
            Some(last) if lines.start < last.end => last.end = last.end.max(lines.end),
            _ => blocks.push(lines),
        }
    }
    if blocks.is_empty() {
        blocks.push(0..editor.info(document)?.lines);
    }
    Ok(blocks)
}

impl LineFilter {
    fn shows(&self, document: DocumentId) -> bool {
        self.listed.as_ref().is_some_and(|(shown, _)| *shown == document)
    }

    fn close(&mut self, editor: &Editor) -> Result<(), Error> {
        self.listed = None;
        self.rows.clear();
        editor.hide_panel(PANEL)
    }

    fn visit(&self, editor: &Editor, row: usize) -> Result<(), Error> {
        let (Some((document, _)), Some(line)) = (&self.listed, self.rows.get(row)) else {
            return Ok(());
        };
        editor.activate(*document)?;
        let at = editor.line_start(*document, *line)?;
        editor.set_selections(*document, vec![Selection { anchor: at, caret: at }])
    }

    fn apply(&mut self, editor: &Editor, form: Form) -> Result<(), Error> {
        let action = form.selected("action", 0);
        let document = editor.active()?;
        if action == 3 {
            self.listed = Some((document, form));
            return self.list(editor);
        }
        let filter = build(editor, &form)?;
        let length = editor.info(document)?.length;
        if !fits(length, filter.cost()) {
            return Err(editor.error("too_large"));
        }
        let mut edits = Vec::new();
        let mut copied = String::new();
        let mut marked = Vec::new();
        let mut count = 0;
        for block in scope(editor, document)? {
            let range = byte_range(editor, document, block.clone())?;
            let text = editor.slice(document, range.clone())?;
            let lines = split_lines(&text);
            let groups = filter.select(&lines);
            count += groups.iter().map(Range::len).sum::<usize>();
            match action {
                0 | 1 => {
                    let gone = if action == 0 {
                        invert(&groups, lines.len())
                    } else {
                        groups
                    };
                    edits.extend(removals(&lines, &gone).into_iter().map(|gone| Edit {
                        range: range.start + gone.start..range.start + gone.end,
                        text: String::new(),
                    }));
                }
                2 => {
                    for (line, _) in groups.iter().flat_map(|group| &lines[group.clone()]) {
                        copied.push_str(line);
                        copied.push('\n');
                    }
                }
                _ => marked.extend(groups.into_iter().flatten().map(|line| block.start + line)),
            }
        }
        if count == 0 {
            return editor.notify(editor.tr("no_match"), Tone::Info);
        }
        match action {
            0 | 1 if edits.is_empty() => {}
            0 | 1 => editor.edit(document, edits)?,
            2 => {
                let language = editor.info(document)?.language;
                editor.new_document(copied, language)?;
            }
            _ => {
                marked.extend(editor.bookmarks(document)?);
                marked.sort_unstable();
                marked.dedup();
                editor.set_bookmarks(document, marked)?;
            }
        }
        editor.notify(editor.tr_with("count", &[("count", &count)]), Tone::Success)
    }

    fn list(&mut self, editor: &Editor) -> Result<(), Error> {
        let Some((document, form)) = &self.listed else {
            return Ok(());
        };
        let filter = build(editor, form)?;
        if !fits(editor.info(*document)?.length, filter.cost()) {
            return Err(editor.error("too_large"));
        }
        let text = editor.text(*document)?;
        let lines = split_lines(&text);
        let groups = filter.select(&lines);
        let count: usize = groups.iter().map(Range::len).sum();
        self.rows = groups.into_iter().flatten().take(MAX_ROWS).collect();
        let items = self.rows.iter().map(|row| {
            let line: String = lines[*row].0.trim().chars().take(300).collect();
            format!("{}: {line}", row + 1)
        });
        let widgets = vec![
            Widget::Label(editor.tr_with("count", &[("count", &count)])),
            Widget::List {
                id: "rows".into(),
                items: items.collect(),
                selected: None,
            },
        ];
        editor.show_panel(PANEL, editor.tr("name"), widgets)
    }
}
