mod codec;
mod number;
mod time;

use bytepad_plugin::{Editor, Error, Event, Plugin, Selection, Value, Widget, register};
use codec::Digits;

const PANEL: &str = "converter";
const MAX_BYTES: usize = 4_000_000;
const TEXT: [&str; 13] = [
    "text-hex",
    "hex-text",
    "text-decimal",
    "decimal-text",
    "text-octal",
    "octal-text",
    "text-binary",
    "binary-text",
    "html-encode",
    "html-decode",
    "unicode-encode",
    "unicode-decode",
    "rot13",
];

#[derive(Default)]
struct Converter {
    visible: bool,
    kind: usize,
    input: String,
    results: Vec<String>,
}

register!(Converter);

impl Plugin for Converter {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } if id == "panel" => {
                self.visible = !self.visible;
                if !self.visible {
                    return editor.hide_panel(PANEL);
                }
                self.take_selection(editor)?;
                self.show(editor)
            }
            Event::Command { id } => convert_selection(editor, &id),
            Event::Panel { widget, value, .. } => {
                match (widget.as_str(), value) {
                    ("kind", Value::Selected(index)) => self.kind = index,
                    ("input", Value::Text(text)) => self.input = text,
                    ("take", _) => self.take_selection(editor)?,
                    ("results", Value::Selected(index)) => {
                        return self
                            .results
                            .get(index)
                            .map_or(Ok(()), |text| editor.insert(text.as_str()));
                    }
                    ("insert", _) => {
                        return self.results.first().map_or(Ok(()), |text| editor.insert(text.as_str()));
                    }
                    _ => {}
                }
                self.show(editor)
            }
            _ => Ok(()),
        }
    }
}

fn check_size(editor: &Editor) -> Result<(), Error> {
    let document = editor.active()?;
    let selected: usize = editor
        .selections(document)?
        .iter()
        .map(|selection| selection.range().len())
        .sum();
    let size = if selected > 0 {
        selected
    } else {
        editor.info(document)?.length
    };
    if size > MAX_BYTES {
        Err(editor.error("too_large"))
    } else {
        Ok(())
    }
}

fn convert_text(editor: &Editor, id: &str, text: &str) -> Result<String, Error> {
    if text.len() > MAX_BYTES {
        return Err(editor.error("too_large"));
    }
    let decode = |digits| codec::decode(text, digits).ok_or_else(|| editor.error("not_text"));
    Ok(match id {
        "text-hex" => codec::encode(text, Digits::Hexadecimal),
        "text-decimal" => codec::encode(text, Digits::Decimal),
        "text-octal" => codec::encode(text, Digits::Octal),
        "text-binary" => codec::encode(text, Digits::Binary),
        "hex-text" => decode(Digits::Hexadecimal)?,
        "decimal-text" => decode(Digits::Decimal)?,
        "octal-text" => decode(Digits::Octal)?,
        "binary-text" => decode(Digits::Binary)?,
        "html-encode" => codec::to_entities(text),
        "html-decode" => codec::from_entities(text),
        "unicode-encode" => codec::to_escapes(text),
        "unicode-decode" => codec::from_escapes(text),
        _ => codec::rot13(text),
    })
}

fn convert_selection(editor: &Editor, id: &str) -> Result<(), Error> {
    check_size(editor)?;
    if id != "unix-date" {
        return editor.transform(|text| convert_text(editor, id, text));
    }
    if editor.selections(editor.active()?)?.iter().all(Selection::is_empty) {
        return Err(editor.error("not_time"));
    }
    let offset = editor.now()?.offset;
    editor.transform(|text| {
        let moment = time::parse(text, offset).ok_or_else(|| editor.error("not_time"))?;
        let body = text.trim();
        let new = if time::is_number(body) {
            moment.iso(Some(offset))
        } else {
            moment.unix()
        };
        Ok(text.replacen(body, &new, 1))
    })
}

impl Converter {
    fn take_selection(&mut self, editor: &Editor) -> Result<(), Error> {
        let document = editor.active()?;
        if let Some(selection) = editor.selections(document)?.first().filter(|s| !s.is_empty()) {
            check_size(editor)?;
            self.input = editor.slice(document, selection.range())?;
        }
        Ok(())
    }

    fn show(&mut self, editor: &Editor) -> Result<(), Error> {
        let mut options = vec![editor.tr("bases"), editor.tr("times")];
        options.extend(TEXT.iter().map(|id| editor.tr(&format!("cmd.{id}"))));
        let mut widgets = vec![
            Widget::Choice {
                id: "kind".into(),
                label: editor.tr("conversion"),
                options,
                selected: self.kind,
            },
            Widget::TextArea {
                id: "input".into(),
                label: editor.tr("input"),
                value: self.input.clone(),
            },
            Widget::Row(vec![Widget::Button {
                id: "take".into(),
                label: editor.tr("take"),
            }]),
            Widget::Separator,
        ];
        let rows = match self.kind {
            0 => self.bases(editor),
            1 => self.times(editor)?,
            kind => {
                let id = TEXT.get(kind - 2).copied().unwrap_or("rot13");
                self.results.clear();
                match convert_text(editor, id, &self.input) {
                    Ok(text) => {
                        widgets.push(Widget::Code(text.chars().take(20_000).collect()));
                        widgets.push(Widget::Button {
                            id: "insert".into(),
                            label: editor.tr("insert"),
                        });
                        self.results.push(text);
                    }
                    Err(error) => widgets.push(Widget::Label(error.0)),
                }
                Vec::new()
            }
        };
        if self.kind < 2 && !self.input.trim().is_empty() {
            if rows.is_empty() {
                let message = if self.kind == 0 {
                    editor.tr("not_number")
                } else {
                    editor.tr("not_time")
                };
                widgets.push(Widget::Label(message));
            } else {
                self.results = rows.iter().map(|row| row[1].clone()).collect();
                widgets.push(Widget::Table {
                    id: "results".into(),
                    columns: vec![editor.tr("format"), editor.tr("value")],
                    rows,
                });
                widgets.push(Widget::Label(editor.tr("hint")));
            }
        }
        editor.show_panel(PANEL, editor.tr("name"), widgets)
    }

    fn bases(&self, editor: &Editor) -> Vec<Vec<String>> {
        let Some(number) = number::parse(&self.input) else {
            return Vec::new();
        };
        let mut rows = vec![
            vec![editor.tr("decimal"), number.show(10)],
            vec![editor.tr("hexadecimal"), number.show(16)],
            vec![editor.tr("octal"), number.show(8)],
            vec![editor.tr("binary"), number.show(2)],
        ];
        if let Some((bits, value)) = number.complement() {
            rows.push(vec![editor.tr_with("complement", &[("bits", &bits)]), value]);
        }
        rows
    }

    fn times(&self, editor: &Editor) -> Result<Vec<Vec<String>>, Error> {
        let offset = editor.now()?.offset;
        let Some(moment) = time::parse(&self.input, offset) else {
            return Ok(Vec::new());
        };
        Ok(vec![
            vec![editor.tr("local"), moment.iso(Some(offset))],
            vec!["UTC".into(), moment.iso(None)],
            vec![editor.tr("seconds"), moment.milliseconds.div_euclid(1000).to_string()],
            vec![editor.tr("milliseconds"), moment.milliseconds.to_string()],
        ])
    }
}
