mod json;
mod toml_text;
mod value;
mod yaml;

use bytepad_plugin::{
    DocumentId, Editor, Error, Event, Plugin, Selection, Value as Field, Widget, register, selected_value,
};
use toml_text::Refusal;
use value::{Fault, Problem, Value};

const MAX_LENGTH: usize = 4 << 20;
const FORMATS: [&str; 3] = ["JSON", "YAML", "TOML"];
const LANGUAGES: [&str; 3] = ["json", "yaml", "toml"];

#[derive(Default)]
struct DataConverter;

register!(DataConverter);

fn parse(text: &str, format: usize) -> Result<Value, Problem> {
    match format {
        0 => json::parse(text),
        1 => yaml::parse(text),
        _ => toml_text::parse(text),
    }
}

fn detect(language: &str, text: &str) -> usize {
    match language {
        "json" | "json5" => return 0,
        "yaml" => return 1,
        "toml" => return 2,
        _ => {}
    }
    let start = text.trim_start();
    if start.starts_with('{') || start.starts_with('[') && !text.contains('=') {
        0
    } else if text.contains('=') && toml_text::parse(text).is_ok() {
        2
    } else {
        1
    }
}

fn locate(text: &str, offset: usize) -> (usize, usize) {
    let before = text
        .get(..offset)
        .unwrap_or(text)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    (before.matches('\n').count(), before[start..].chars().count())
}

fn chosen(editor: &Editor, document: DocumentId) -> Result<(usize, String), Error> {
    if editor.info(document)?.length > MAX_LENGTH {
        return Err(editor.error("too_complex"));
    }
    if let [selection] = editor.selections(document)?.as_slice()
        && !selection.is_empty()
    {
        let range = selection.range();
        return Ok((range.start, editor.slice(document, range)?));
    }
    Ok((0, editor.text(document)?))
}

fn ask(editor: &Editor) -> Result<(), Error> {
    let document = editor.active()?;
    let (_, text) = chosen(editor, document)?;
    let source = detect(&editor.info(document)?.language, &text);
    let last = editor
        .load_data("target")?
        .and_then(|text| text.parse().ok())
        .unwrap_or(0);
    let target = if last == source || last > 2 {
        (source + 1) % 3
    } else {
        last
    };
    let choice = |id: &str, selected| Widget::Choice {
        id: id.into(),
        label: editor.tr(id),
        options: FORMATS.map(String::from).to_vec(),
        selected,
    };
    let widgets = vec![
        choice("source", source),
        choice("target", target),
        Widget::Label(editor.tr("comments")),
    ];
    editor.show_dialog("convert", editor.tr("title"), editor.tr("run"), widgets)
}

fn explain(editor: &Editor, problem: &Problem, format: &str, line: usize, column: usize) -> Error {
    Error(match &problem.fault {
        Fault::Invalid => editor.tr_with(
            "invalid",
            &[("format", &format), ("line", &(line + 1)), ("column", &(column + 1))],
        ),
        Fault::Repeated(key) => editor.tr_with("repeated", &[("key", key), ("line", &(line + 1))]),
        Fault::Key => editor.tr_with("bad_key", &[("line", &(line + 1))]),
        Fault::Complex => editor.tr("too_complex"),
    })
}

fn convert(editor: &Editor, values: &[(String, Field)]) -> Result<(), Error> {
    let source = selected_value(values, "source").min(2);
    let target = selected_value(values, "target").min(2);
    editor.store_data("target", Some(target.to_string()))?;
    let document = editor.active()?;
    let (shift, text) = chosen(editor, document)?;
    let value = match parse(&text, source) {
        Ok(value) => value,
        Err(problem) => {
            let caret = shift + problem.at;
            editor.set_selections(document, vec![Selection { anchor: caret, caret }])?;
            let (line, column) = locate(&editor.text(document)?, caret);
            return Err(explain(editor, &problem, FORMATS[source], line, column));
        }
    };
    let indent = editor.info(document)?.indent;
    let unit = if indent.use_spaces || source == 1 {
        " ".repeat(indent.width)
    } else {
        "\t".into()
    };
    let written = match target {
        0 => json::write(&value, &unit),
        1 => yaml::write(&value),
        _ => toml_text::write(&value).map_err(|refusal| match refusal {
            Refusal::NoTable => editor.error("needs_table"),
            Refusal::Null(key) => Error(editor.tr_with("no_null", &[("key", &key)])),
        })?,
    };
    let new = editor.new_document(written, LANGUAGES[target])?;
    editor.set_selections(new, vec![Selection::default()])
}

impl Plugin for DataConverter {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { .. } => ask(editor),
            Event::Dialog { values, .. } => convert(editor, &values),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_formats() {
        assert_eq!(detect("text", " {\"a\": 1}"), 0);
        assert_eq!(detect("text", "[a]\nb = 1"), 2);
        assert_eq!(detect("text", "a: 1"), 1);
        assert_eq!(detect("toml", "a: 1"), 2);
        assert_eq!(locate("a\r\nè b", 6), (1, 2));
    }
}
