mod format;
mod split;
mod token;
mod words;

use bytepad_plugin::{DocumentInfo, Editor, Error, Event, Plugin, Value, Widget, register, selected_value};
use format::{Case, Fault, Style, format, minify};
use token::Dialect;

const MAX_LENGTH: usize = 6 << 20;

#[derive(Default)]
struct SqlFormatter;

register!(SqlFormatter);

fn option(editor: &Editor, key: &str) -> Result<usize, Error> {
    let saved = editor.load_data(key)?;
    Ok(saved.and_then(|text| text.parse().ok()).unwrap_or(0))
}

fn style(editor: &Editor, info: &DocumentInfo) -> Result<Style, Error> {
    let unit = match option(editor, "indent")? {
        1 => "  ".into(),
        2 => "    ".into(),
        3 => "\t".into(),
        _ if info.indent.use_spaces => " ".repeat(info.indent.width),
        _ => "\t".into(),
    };
    let case = match option(editor, "case")? {
        1 => Case::Lower,
        2 => Case::Keep,
        _ => Case::Upper,
    };
    let newline = match info.line_ending.as_str() {
        "crlf" => "\r\n",
        "cr" => "\r",
        _ => "\n",
    };
    Ok(Style {
        case,
        unit,
        newline: newline.into(),
        dialect: Dialect::of(&info.language),
    })
}

fn options(editor: &Editor) -> Result<(), Error> {
    let choice = |id: &str, options: Vec<String>, selected| Widget::Choice {
        id: id.into(),
        label: editor.tr(id),
        options,
        selected,
    };
    let cases = vec![editor.tr("upper"), editor.tr("lower"), editor.tr("keep")];
    let indents = vec![
        editor.tr("from_document"),
        editor.tr_with("spaces", &[("count", &2)]),
        editor.tr_with("spaces", &[("count", &4)]),
        editor.tr("tab"),
    ];
    let widgets = vec![
        choice("case", cases, option(editor, "case")?.min(2)),
        choice("indent", indents, option(editor, "indent")?.min(3)),
    ];
    editor.show_dialog("options", editor.tr("title"), editor.tr("save"), widgets)
}

fn save(editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
    for key in ["case", "indent"] {
        editor.store_data(key, Some(selected_value(values, key).to_string()))?;
    }
    Ok(())
}

fn reshape(editor: &Editor, change: fn(&str, &Style) -> Result<String, Fault>) -> Result<(), Error> {
    let info = editor.info(editor.active()?)?;
    let style = style(editor, &info)?;
    if info.length > MAX_LENGTH {
        return Err(editor.error("too_large"));
    }
    editor.transform(|text| {
        let body = text.trim();
        let new = change(body, &style).map_err(|fault| {
            let Fault::Unfinished(at) = fault else {
                return editor.error("too_large");
            };
            let start = text.len() - text.trim_start().len();
            let before = text[..start + at].replace("\r\n", "\n");
            let line = before.matches(['\n', '\r']).count() + 1;
            Error(editor.tr_with("unfinished", &[("line", &line)]))
        })?;
        let lead = &text[..text.len() - text.trim_start().len()];
        let tail = &text[text.trim_end().len().max(lead.len())..];
        Ok(format!("{lead}{new}{tail}"))
    })
}

impl Plugin for SqlFormatter {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } => match id.as_str() {
                "format" => reshape(editor, format),
                "minify" => reshape(editor, minify),
                _ => options(editor),
            },
            Event::Dialog { values, .. } => save(editor, &values),
            _ => Ok(()),
        }
    }
}
