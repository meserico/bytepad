mod change;
mod decimal;

use bytepad_plugin::{
    Edit, Editor, Error, Event, Plugin, Selection, Value, Widget, register, selected_value, text_value,
};
use change::{Kind, Sequence};
use decimal::{Decimal, Style};

const PANEL: &str = "statistics";
const COMMA: &str = "decimal-comma";
const FORMATS: [&str; 2] = ["1,234.56", "1.234,56"];
const TARGETS: [(&str, char, Option<char>); 6] = [
    ("1234.56", '.', None),
    ("1234,56", ',', None),
    ("1,234.56", '.', Some(',')),
    ("1.234,56", ',', Some('.')),
    ("1 234,56", ',', Some(' ')),
    ("1'234.56", '.', Some('\'')),
];
const KINDS: [Kind; 6] = [
    Kind::Decimal,
    Kind::Hexadecimal,
    Kind::Octal,
    Kind::Binary,
    Kind::Letters,
    Kind::Capitals,
];
const COMMA_LOCALES: &str = " it de fr es pt nl pl cs sk ru uk be bg hr sr sl ro hu tr el da nb no nn sv fi et lv lt is id vi ca gl eu mk sq az kk ka hy ";
const MAX_ITEMS: usize = 100_000;
const MAX_WIDTH: usize = 100;
const MAX_BYTES: usize = 1_300_000;

#[derive(Default)]
struct NumberTools {
    visible: bool,
    comma: bool,
    loaded: bool,
}

register!(NumberTools);

impl Plugin for NumberTools {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        if let Event::Startup { locale, .. } = &event {
            let language = locale.split(['-', '_']).next().unwrap_or_default();
            self.comma = COMMA_LOCALES.contains(&format!(" {language} "));
        }
        if !self.loaded {
            self.loaded = true;
            if let Some(stored) = editor.load_data(COMMA)? {
                self.comma = stored == "yes";
            }
        }
        match event {
            Event::Command { id } => match id.as_str() {
                "statistics" => {
                    self.visible = !self.visible;
                    if self.visible {
                        self.show(editor)
                    } else {
                        editor.hide_panel(PANEL)
                    }
                }
                "increase" => self.step(editor, "1"),
                "decrease" => self.step(editor, "-1"),
                _ => self.ask(editor, &id),
            },
            Event::Dialog { dialog, values } => self.on_dialog(editor, &dialog, &values),
            Event::Panel {
                value: Value::Selected(index),
                ..
            } => {
                self.remember(editor, index)?;
                self.show(editor)
            }
            Event::DocumentActivated { .. } | Event::TextChanged { .. } | Event::SelectionChanged { .. }
                if self.visible =>
            {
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

fn input(id: &str, label: String, value: &str) -> Widget {
    Widget::Input {
        id: id.into(),
        label,
        value: value.into(),
    }
}

impl NumberTools {
    fn remember(&mut self, editor: &Editor, index: usize) -> Result<(), Error> {
        self.comma = index == 1;
        editor.store_data(COMMA, Some(if self.comma { "yes" } else { "no" }.into()))
    }

    fn format(&self, editor: &Editor) -> Widget {
        Widget::Choice {
            id: "format".into(),
            label: editor.tr("format"),
            options: FORMATS.map(str::to_owned).into(),
            selected: usize::from(self.comma),
        }
    }

    fn step(&self, editor: &Editor, step: &str) -> Result<(), Error> {
        let step = Decimal::parse(step).ok_or_else(|| editor.error("bad_number"))?;
        check_size(editor)?;
        editor.transform(|text| Ok(change::step(text, self.comma, step)))
    }

    fn ask(&self, editor: &Editor, id: &str) -> Result<(), Error> {
        let (title, widgets) = match id {
            "change" => (
                editor.tr("change_title"),
                vec![input("step", editor.tr("add"), "10"), self.format(editor)],
            ),
            "round" => (
                editor.tr("round_title"),
                vec![input("places", editor.tr("places"), "2"), self.format(editor)],
            ),
            "separators" => (
                editor.tr("separators_title"),
                vec![
                    self.format(editor),
                    Widget::Choice {
                        id: "target".into(),
                        label: editor.tr("target"),
                        options: TARGETS.map(|(name, ..)| name.to_owned()).into(),
                        selected: 0,
                    },
                ],
            ),
            _ => (
                editor.tr("sequence_title"),
                vec![
                    input("start", editor.tr("start"), "1"),
                    input("step", editor.tr("step"), "1"),
                    input("width", editor.tr("width"), "0"),
                    Widget::Choice {
                        id: "kind".into(),
                        label: editor.tr("kind"),
                        options: vec![
                            editor.tr("decimal"),
                            editor.tr("hexadecimal"),
                            editor.tr("octal"),
                            editor.tr("binary"),
                            "a, b, c".into(),
                            "A, B, C".into(),
                        ],
                        selected: 0,
                    },
                    input("count", editor.tr("count"), "10"),
                ],
            ),
        };
        editor.show_dialog(id, title, editor.tr("run"), widgets)
    }

    fn on_dialog(&mut self, editor: &Editor, dialog: &str, values: &[(String, Value)]) -> Result<(), Error> {
        let whole = |id: &str, highest: usize| {
            let text = text_value(values, id).trim();
            let number = if text.is_empty() { Some(0) } else { text.parse().ok() };
            number
                .filter(|number| *number <= highest)
                .ok_or_else(|| editor.error("bad_number"))
        };
        if dialog == "sequence" {
            let kind = KINDS
                .get(selected_value(values, "kind"))
                .copied()
                .unwrap_or(Kind::Decimal);
            let (start, step) = (text_value(values, "start"), text_value(values, "step"));
            let sequence = Sequence::new(start, step, whole("width", MAX_WIDTH)?, kind);
            let sequence = sequence.ok_or_else(|| editor.error("bad_number"))?;
            return self.insert(editor, sequence, whole("count", MAX_ITEMS)?);
        }
        self.remember(editor, selected_value(values, "format"))?;
        check_size(editor)?;
        match dialog {
            "change" => self.step(editor, text_value(values, "step")),
            "round" => {
                let places = whole("places", 30)? as u32;
                editor.transform(|text| Ok(change::round(text, self.comma, places)))
            }
            _ => {
                let (_, decimal, group) = TARGETS[selected_value(values, "target").min(TARGETS.len() - 1)];
                editor.transform(|text| Ok(change::separate(text, self.comma, decimal, group)))
            }
        }
    }

    fn insert(&self, editor: &Editor, sequence: Sequence, count: usize) -> Result<(), Error> {
        let document = editor.active()?;
        let selections = editor.selections(document)?;
        let mut edits = Vec::new();
        if let [selection] = selections.as_slice() {
            let range = selection.range();
            let first = editor.line_at(document, range.start)?;
            let mut last = editor.line_at(document, range.end)?;
            if last > first {
                if editor.line_start(document, last)? == range.end {
                    last -= 1;
                }
                let from = editor.line_start(document, first)?;
                let text = editor.slice(document, from..range.end)?;
                let mut at = from;
                for (index, line) in text.split_inclusive('\n').take(last - first + 1).enumerate() {
                    edits.push(Edit {
                        range: at..at,
                        text: sequence.at(index, self.comma),
                    });
                    at += line.len();
                }
            } else {
                let lines: Vec<String> = (0..count.max(1)).map(|index| sequence.at(index, self.comma)).collect();
                edits.push(Edit {
                    range,
                    text: lines.join("\n"),
                });
            }
        } else {
            edits.extend(selections.iter().enumerate().map(|(index, selection)| Edit {
                range: selection.range(),
                text: sequence.at(index, self.comma),
            }));
        }
        editor.edit(document, edits)
    }

    fn show(&self, editor: &Editor) -> Result<(), Error> {
        if let Err(error) = check_size(editor) {
            return editor.show_panel(PANEL, editor.tr("name"), vec![Widget::Label(error.0)]);
        }
        let document = editor.active()?;
        let selections = editor.selections(document)?;
        let mut texts = Vec::new();
        if selections.iter().all(Selection::is_empty) {
            texts.push(editor.text(document)?);
        } else {
            for selection in selections.iter().filter(|selection| !selection.is_empty()) {
                texts.push(editor.slice(document, selection.range())?);
            }
        }
        let mut widgets = vec![self.format(editor), Widget::Separator];
        match change::statistics(texts.iter().map(String::as_str), self.comma) {
            None => widgets.push(Widget::Label(editor.tr("none"))),
            Some(found) => {
                let style = Style {
                    decimal: if self.comma { ',' } else { '.' },
                    group: None,
                    width: 1,
                };
                let show = |number: Option<Decimal>| number.map_or("-".to_owned(), |number| number.show(style));
                for (label, value) in [
                    (editor.tr("sum"), show(found.sum)),
                    (editor.tr("average"), show(found.average)),
                    (editor.tr("smallest"), show(Some(found.smallest))),
                    (editor.tr("largest"), show(Some(found.largest))),
                    (editor.tr("how_many"), found.count.to_string()),
                ] {
                    widgets.push(Widget::Label(label));
                    widgets.push(Widget::Code(value));
                }
            }
        }
        editor.show_panel(PANEL, editor.tr("name"), widgets)
    }
}
