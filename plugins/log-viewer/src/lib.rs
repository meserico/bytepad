mod level;

use bytepad_plugin::{
    Decorations, DocumentId, Editor, Error, Event, LineTone, Plugin, Selection, Tone, Value, Widget, checked_value,
    register, selected_value, text_value,
};
use level::{Level, Line, read};
use std::collections::HashMap;

const PANEL: &str = "log";
const MAX_ROWS: usize = 5000;
const MAX_LENGTH: usize = 2 << 20;
const MAX_COLORED: usize = 50_000;
const LEVELS: [Level; 4] = [Level::Error, Level::Warning, Level::Info, Level::Debug];

#[derive(Default)]
struct LogViewer {
    visible: bool,
    choices: HashMap<DocumentId, bool>,
    decorated: Vec<DocumentId>,
    only: usize,
    document: Option<DocumentId>,
    rows: Vec<(usize, usize)>,
}

register!(LogViewer);

impl Plugin for LogViewer {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } => match id.as_str() {
                "highlight" => self.toggle_highlight(editor),
                "next-error" => step(editor, true),
                "previous-error" => step(editor, false),
                "extract" => ask(editor),
                _ if self.visible => {
                    self.visible = false;
                    editor.hide_panel(PANEL)
                }
                _ => {
                    self.visible = true;
                    self.refresh(editor, true)
                }
            },
            Event::Dialog { values, .. } => extract(editor, &values),
            Event::Panel { widget, value, .. } => match (widget.as_str(), value) {
                ("show", Value::Selected(index)) => {
                    self.only = index;
                    self.refresh(editor, true)
                }
                ("highlight", _) => self.toggle_highlight(editor),
                ("next", _) => step(editor, true),
                ("previous", _) => step(editor, false),
                ("lines", Value::Selected(row)) => self.go(editor, row),
                _ => Ok(()),
            },
            Event::TextChanged { document } => {
                if self.document == Some(document) || editor.active()? == document {
                    self.refresh(editor, true)?;
                }
                Ok(())
            }
            Event::LanguageChanged { .. } => self.refresh(editor, true),
            Event::Startup { .. } | Event::DocumentActivated { .. } => self.refresh(editor, false),
            Event::DocumentClosed { document } => {
                self.choices.remove(&document);
                self.decorated.retain(|known| *known != document);
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

fn cut(text: &str, length: usize) -> &str {
    let mut end = text.len().min(length);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

struct Tail {
    text: String,
    start: usize,
    first_line: usize,
}

fn tail(editor: &Editor, document: DocumentId) -> Result<Tail, Error> {
    let length = editor.info(document)?.length;
    if length <= MAX_LENGTH {
        return Ok(Tail {
            text: editor.text(document)?,
            start: 0,
            first_line: 0,
        });
    }
    let first_line = editor.line_at(document, length - MAX_LENGTH)? + 1;
    let start = editor.line_start(document, first_line)?;
    Ok(Tail {
        text: editor.slice(document, start..length)?,
        start,
        first_line,
    })
}

fn caret_of(editor: &Editor, document: DocumentId) -> Result<usize, Error> {
    Ok(editor.selections(document)?.first().map_or(0, |s| s.range().start))
}

fn step(editor: &Editor, forward: bool) -> Result<(), Error> {
    let document = editor.active()?;
    let tail = tail(editor, document)?;
    let lines = read(&tail.text);
    let caret = caret_of(editor, document)?;
    let is_error = |line: &&Line| line.level == Some(Level::Error) && !line.continues;
    let mut errors = lines.iter().filter(is_error);
    let found = if forward {
        errors
            .clone()
            .find(|line| line.range.start + tail.start > caret)
            .or_else(|| errors.next())
    } else {
        errors
            .clone()
            .rfind(|line| line.range.end + tail.start < caret)
            .or_else(|| errors.next_back())
    };
    let Some(line) = found else {
        return editor.notify(editor.tr("no_errors"), Tone::Success);
    };
    let selection = Selection {
        anchor: line.range.start + tail.start,
        caret: line.range.end + tail.start,
    };
    editor.set_selections(document, vec![selection])
}

fn titles(editor: &Editor, lines: &[Line]) -> Vec<String> {
    let count = |level| {
        lines
            .iter()
            .filter(|line| line.level == Some(level) && !line.continues)
            .count()
    };
    let counts = LEVELS.map(count);
    vec![
        editor.tr_with("all", &[("count", &lines.len())]),
        editor.tr_with("errors", &[("count", &counts[0])]),
        editor.tr_with("warnings", &[("count", &counts[1])]),
        editor.tr_with("infos", &[("count", &counts[2])]),
        editor.tr_with("debugs", &[("count", &counts[3])]),
    ]
}

fn level_choice(index: usize) -> Option<Level> {
    index.checked_sub(1).and_then(|index| LEVELS.get(index)).copied()
}

fn ask(editor: &Editor) -> Result<(), Error> {
    let lines = read(&tail(editor, editor.active()?)?.text);
    let widgets = vec![
        Widget::Choice {
            id: "level".into(),
            label: editor.tr("level"),
            options: titles(editor, &lines),
            selected: 1,
        },
        Widget::Input {
            id: "contains".into(),
            label: editor.tr("contains"),
            value: String::new(),
        },
        Widget::Checkbox {
            id: "ignore_case".into(),
            label: editor.tr("ignore_case"),
            value: true,
        },
    ];
    editor.show_dialog("extract", editor.tr("extract_title"), editor.tr("extract"), widgets)
}

fn collect(text: &str, level: Option<Level>, wanted: &str, ignore_case: bool) -> String {
    let fold = |text: &str| {
        if ignore_case {
            text.to_lowercase()
        } else {
            text.to_owned()
        }
    };
    let wanted = fold(wanted);
    let lines = read(text);
    let mut out = String::new();
    let mut taken = false;
    for line in &lines {
        let body = &text[line.range.clone()];
        let matches = |body: &str| wanted.is_empty() || fold(body).contains(&wanted);
        taken = if line.continues {
            taken || matches(body) && level.is_none()
        } else {
            level.is_none_or(|level| line.level == Some(level)) && !body.is_empty() && matches(body)
        };
        if taken {
            out.push_str(body);
            out.push('\n');
        }
    }
    out
}

fn extract(editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
    let document = editor.active()?;
    let level = level_choice(selected_value(values, "level"));
    let wanted = text_value(values, "contains");
    let found = collect(
        &tail(editor, document)?.text,
        level,
        wanted,
        checked_value(values, "ignore_case"),
    );
    if found.is_empty() {
        return Err(editor.error("nothing"));
    }
    let new = editor.new_document(found, "log")?;
    editor.set_selections(new, vec![Selection::default()])
}

impl LogViewer {
    fn is_on(&self, editor: &Editor, document: DocumentId) -> Result<bool, Error> {
        match self.choices.get(&document) {
            Some(choice) => Ok(*choice),
            None => Ok(editor.info(document)?.language == "log"),
        }
    }

    fn toggle_highlight(&mut self, editor: &Editor) -> Result<(), Error> {
        let document = editor.active()?;
        let on = !self.is_on(editor, document)?;
        self.choices.insert(document, on);
        self.refresh(editor, true)
    }

    fn go(&self, editor: &Editor, row: usize) -> Result<(), Error> {
        let (Some(document), Some(&(anchor, caret))) = (self.document, self.rows.get(row)) else {
            return Ok(());
        };
        editor.activate(document)?;
        editor.set_selections(document, vec![Selection { anchor, caret }])
    }

    fn refresh(&mut self, editor: &Editor, changed: bool) -> Result<(), Error> {
        let Ok(document) = editor.active() else { return Ok(()) };
        let on = self.is_on(editor, document)?;
        let decorated = self.decorated.contains(&document);
        let draws = on && (changed || !decorated);
        let lists = self.visible && (changed || self.document != Some(document));
        if !on && decorated {
            self.decorated.retain(|known| *known != document);
            editor.decorate(document, Decorations::default())?;
        }
        if !draws && !lists {
            return Ok(());
        }
        let tail = tail(editor, document)?;
        let lines = read(&tail.text);
        if draws {
            self.decorated.retain(|known| *known != document);
            self.decorated.push(document);
            editor.decorate(document, colors(&lines, tail.first_line))?;
        }
        if lists {
            self.show(editor, document, &tail, &lines, on)?;
        }
        Ok(())
    }

    fn show(
        &mut self,
        editor: &Editor,
        document: DocumentId,
        tail: &Tail,
        lines: &[Line],
        on: bool,
    ) -> Result<(), Error> {
        let level = level_choice(self.only);
        let wanted = |line: &Line| level.is_none_or(|level| line.level == Some(level) && !line.continues);
        let rows = lines.iter().enumerate().filter(|(_, line)| wanted(line)).take(MAX_ROWS);
        let mut items = Vec::new();
        self.rows.clear();
        for (index, line) in rows {
            let mut item = (index + tail.first_line + 1).to_string();
            item.push_str(": ");
            item.push_str(cut(tail.text[line.range.clone()].trim_start(), 200));
            items.push(item);
            self.rows
                .push((line.range.start + tail.start, line.range.end + tail.start));
        }
        let button = |id: &str, label| Widget::Button { id: id.into(), label };
        let widgets = vec![
            Widget::Checkbox {
                id: "highlight".into(),
                label: editor.tr("highlight"),
                value: on,
            },
            Widget::Choice {
                id: "show".into(),
                label: editor.tr("show"),
                options: titles(editor, lines),
                selected: self.only,
            },
            Widget::Row(vec![
                button("previous", editor.tr("previous")),
                button("next", editor.tr("next")),
            ]),
            Widget::Row(match tail.start {
                0 => Vec::new(),
                _ => vec![Widget::Label(editor.tr("only_end"))],
            }),
            Widget::List {
                id: "lines".into(),
                items,
                selected: None,
            },
        ];
        self.document = Some(document);
        editor.show_panel(PANEL, editor.tr("title"), widgets)
    }
}

fn colors(lines: &[Line], first: usize) -> Decorations {
    let tone = |level| match level {
        Level::Error => LineTone::Error,
        Level::Warning => LineTone::Warning,
        Level::Info | Level::Debug => LineTone::Muted,
    };
    let colored = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.level.is_some())
        .take(MAX_COLORED);
    Decorations {
        lines: colored
            .filter_map(|(index, line)| Some((first + index, tone(line.level?))))
            .collect(),
        ..Decorations::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_with_traces() {
        let text = "ERROR one\r\n  at x\r\nINFO two\r\nplain One\r\nerror: three\n";
        assert_eq!(
            collect(text, Some(Level::Error), "", false),
            "ERROR one\n  at x\nerror: three\n"
        );
        assert_eq!(collect(text, None, "one", true), "ERROR one\n  at x\nplain One\n");
        assert_eq!(collect(text, Some(Level::Error), "One", false), "");
        assert_eq!(collect("", None, "", true), "");
    }
}
