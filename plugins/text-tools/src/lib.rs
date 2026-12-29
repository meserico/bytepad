use bytepad_plugin::{DocumentId, Edit, Editor, Error, Event, Plugin, Value, Widget, register};

const PANEL: &str = "statistics";
const TRIM: &str = "trim-on-save";

#[derive(Default)]
struct TextTools {
    visible: bool,
}

register!(TextTools);

impl Plugin for TextTools {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } if id == "number-lines" => number_lines(editor),
            Event::Command { id } if id == "statistics" => {
                self.visible = !self.visible;
                if self.visible {
                    refresh(editor)
                } else {
                    editor.hide_panel(PANEL)
                }
            }
            Event::Panel {
                widget,
                value: Value::Checked(on),
                ..
            } if widget == TRIM => {
                editor.store_data(TRIM, on.then(|| "yes".into()))?;
                refresh(editor)
            }
            Event::BeforeSave { document, .. } if editor.load_data(TRIM)?.is_some() => trim(editor, document),
            Event::DocumentActivated { .. } | Event::TextChanged { .. } | Event::SelectionChanged { .. }
                if self.visible =>
            {
                refresh(editor)
            }
            _ => Ok(()),
        }
    }
}

fn number_lines(editor: &Editor) -> Result<(), Error> {
    let document = editor.active()?;
    let selection = editor
        .selections(document)?
        .first()
        .copied()
        .unwrap_or_default()
        .range();
    let first = editor.line_at(document, selection.start)?;
    let last = editor.line_at(document, selection.end)?;
    let width = (last - first + 1).to_string().len();
    let mut edits = Vec::new();
    for (index, line) in (first..=last).enumerate() {
        let start = editor.line_start(document, line)?;
        edits.push(Edit {
            range: start..start,
            text: format!("{:>width$}. ", index + 1),
        });
    }
    editor.edit(document, edits)
}

fn trim(editor: &Editor, document: DocumentId) -> Result<(), Error> {
    let mut edits = Vec::new();
    let mut start = 0;
    for line in editor.text(document)?.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let kept = body.trim_end().len();
        if kept < body.len() {
            edits.push(Edit {
                range: start + kept..start + body.len(),
                text: String::new(),
            });
        }
        start += line.len();
    }
    if edits.is_empty() {
        Ok(())
    } else {
        editor.edit(document, edits)
    }
}

fn refresh(editor: &Editor) -> Result<(), Error> {
    let document = editor.active()?;
    let info = editor.info(document)?;
    let selection = editor.selections(document)?.first().copied().unwrap_or_default();
    let (scope, text) = if selection.is_empty() {
        (info.title, editor.text(document)?)
    } else {
        (editor.tr("selection"), editor.slice(document, selection.range())?)
    };
    let words = text.split_whitespace().count();
    let widgets = vec![
        Widget::Heading(scope),
        Widget::Label(editor.tr_with("words", &[("count", &words)])),
        Widget::Label(editor.tr_with("characters", &[("count", &text.chars().count())])),
        Widget::Label(editor.tr_with("lines", &[("count", &text.lines().count())])),
        Widget::Label(editor.tr_with("time", &[("count", &words.div_ceil(200))])),
        Widget::Separator,
        Widget::Checkbox {
            id: TRIM.into(),
            label: editor.tr("trim"),
            value: editor.load_data(TRIM)?.is_some(),
        },
    ];
    editor.show_panel(PANEL, editor.tr("title"), widgets)
}
