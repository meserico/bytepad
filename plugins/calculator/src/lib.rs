mod eval;
mod lexer;
mod number;

use bytepad_plugin::{DocumentId, Edit, Editor, Error, Event, Plugin, Tone, Widget, register};
use eval::{Variables, collect, read, solve};
use number::Fault;

const PANEL: &str = "calculator";
const REACH: usize = 1 << 17;
const MAX_BYTES: usize = 100_000;

#[derive(Default)]
struct Calculator {
    visible: bool,
}

register!(Calculator);

impl Plugin for Calculator {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } if id == "panel" => {
                self.visible = !self.visible;
                if self.visible {
                    show(editor)
                } else {
                    editor.hide_panel(PANEL)
                }
            }
            Event::Command { id } | Event::Panel { widget: id, .. } if id != "names" => {
                apply(editor, id == "append")?;
                if self.visible { show(editor) } else { Ok(()) }
            }
            Event::DocumentActivated { .. } | Event::TextChanged { .. } | Event::SelectionChanged { .. }
                if self.visible =>
            {
                show(editor)
            }
            _ => Ok(()),
        }
    }
}

fn explain(editor: &Editor, fault: &Fault) -> String {
    match fault {
        Fault::Syntax => editor.tr("syntax"),
        Fault::ZeroDivision => editor.tr("zero"),
        Fault::Undefined => editor.tr("undefined"),
        Fault::Unknown(name) => editor.tr_with("unknown", &[("name", name)]),
    }
}

fn earlier(editor: &Editor, document: DocumentId, at: usize) -> Result<Variables, Error> {
    let line = editor.line_start(document, editor.line_at(document, at)?)?;
    let from = line.saturating_sub(REACH);
    let text = editor.slice(document, from..line)?;
    let whole = if from == 0 {
        0
    } else {
        text.find('\n').map_or(text.len(), |at| at + 1)
    };
    Ok(collect(&text[whole..]))
}

fn targets(editor: &Editor, document: DocumentId) -> Result<Vec<(usize, String)>, Error> {
    let mut targets: Vec<(usize, String)> = Vec::new();
    let mut size = 0;
    for selection in editor.selections(document)? {
        let mut range = selection.range();
        if range.is_empty() {
            let line = editor.line_at(document, range.start)?;
            range = editor.line_start(document, line)?..editor.line_start(document, line + 1)?;
        }
        size += range.len();
        if size > MAX_BYTES {
            return Err(editor.error("too_large"));
        }
        if targets
            .last()
            .is_none_or(|(start, text)| start + text.len() <= range.start)
        {
            targets.push((range.start, editor.slice(document, range)?));
        }
    }
    Ok(targets)
}

fn apply(editor: &Editor, append: bool) -> Result<(), Error> {
    let document = editor.active()?;
    let mut edits = Vec::new();
    let mut failure = None;
    let mut solved = 0;
    for (start, text) in targets(editor, document)? {
        let mut variables = earlier(editor, document, start)?;
        let mut at = start;
        for line in text.split_inclusive('\n') {
            let from = at;
            at += line.len();
            let Some(parts) = read(line) else { continue };
            match solve(line, &parts, &mut variables) {
                Err(fault) => failure = failure.or(Some(fault)),
                Ok(result) => {
                    solved += 1;
                    let same = line[parts.expression.clone()] == result.text;
                    let (range, text) = match append {
                        true if same && parts.result.is_empty() => continue,
                        true => (parts.result, format!(" = {}", result.text)),
                        false => (parts.expression.start..parts.result.end, result.text),
                    };
                    edits.push(Edit {
                        range: from + range.start..from + range.end,
                        text,
                    });
                }
            }
        }
    }
    if !edits.is_empty() {
        editor.edit(document, edits)
    } else if solved > 0 {
        Ok(())
    } else {
        editor.notify(explain(editor, &failure.unwrap_or(Fault::Syntax)), Tone::Error)
    }
}

fn show(editor: &Editor) -> Result<(), Error> {
    let document = editor.active()?;
    let button = |id: &str, label: String| Widget::Button { id: id.into(), label };
    let mut widgets = Vec::new();
    let mut variables = Variables::new();
    let found = match targets(editor, document) {
        Ok(found) => found.into_iter().next(),
        Err(error) => {
            widgets.push(Widget::Label(error.0));
            None
        }
    };
    if let Some((start, text)) = found {
        variables = earlier(editor, document, start)?;
        let mut last = None;
        for line in text.lines().filter(|line| line.len() < 1000) {
            if let Some(parts) = read(line) {
                last = Some((
                    line[parts.expression.clone()].to_owned(),
                    solve(line, &parts, &mut variables),
                ));
            }
        }
        match last {
            Some((expression, Ok(result))) => {
                widgets.push(Widget::Code(expression));
                widgets.push(Widget::Heading(format!("= {}", result.text)));
                widgets.push(Widget::Row(vec![
                    button("replace", editor.tr("replace")),
                    button("append", editor.tr("append")),
                ]));
            }
            Some((expression, Err(fault))) => {
                widgets.push(Widget::Code(expression.chars().take(200).collect()));
                widgets.push(Widget::Label(explain(editor, &fault)));
            }
            None => widgets.push(Widget::Label(editor.tr("empty"))),
        }
    }
    if !variables.is_empty() {
        widgets.push(Widget::Separator);
        let rows = variables
            .iter()
            .take(5000)
            .map(|(name, value)| vec![name.clone(), value.show(false)]);
        widgets.push(Widget::Table {
            id: "names".into(),
            columns: vec![editor.tr("variable"), editor.tr("value")],
            rows: rows.collect(),
        });
    }
    editor.show_panel(PANEL, editor.tr("name"), widgets)
}
