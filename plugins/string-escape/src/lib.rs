mod formats;

use bytepad_plugin::{Editor, Error, Event, Plugin, Widget, checked_value, register, selected_value};
use formats::{FORMATS, escape, unescape};

const LAST: &str = "last";
const MAX_BYTES: usize = 4_000_000;

#[derive(Default)]
struct StringEscape;

register!(StringEscape);

fn load(editor: &Editor) -> Result<(usize, bool), Error> {
    let stored = editor.load_data(LAST)?.unwrap_or_default();
    let (format, quotes) = stored.split_once(' ').unwrap_or_default();
    let format = format.parse().ok().filter(|index| *index < FORMATS.len());
    Ok((format.unwrap_or(0), quotes == "quotes"))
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

fn convert(editor: &Editor, (format, quotes): (usize, bool), back: bool) -> Result<(), Error> {
    check_size(editor)?;
    let format = FORMATS[format.min(FORMATS.len() - 1)].0;
    editor.transform(|text| {
        Ok(if back {
            unescape(text, format, quotes)
        } else {
            escape(text, format, quotes)
        })
    })
}

impl Plugin for StringEscape {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } if id == "again-escape" => convert(editor, load(editor)?, false),
            Event::Command { id } if id == "again-unescape" => convert(editor, load(editor)?, true),
            Event::Command { id } => {
                let (format, quotes) = load(editor)?;
                let names = FORMATS.iter().map(|(_, name)| match *name {
                    "" => editor.tr("regex"),
                    name => name.to_owned(),
                });
                let widgets = vec![
                    Widget::Choice {
                        id: "format".into(),
                        label: editor.tr("format"),
                        options: names.collect(),
                        selected: format,
                    },
                    Widget::Choice {
                        id: "direction".into(),
                        label: editor.tr("direction"),
                        options: vec![editor.tr("escape"), editor.tr("unescape")],
                        selected: usize::from(id == "unescape"),
                    },
                    Widget::Checkbox {
                        id: "quotes".into(),
                        label: editor.tr("quotes"),
                        value: quotes,
                    },
                ];
                editor.show_dialog("escape", editor.tr("name"), editor.tr("run"), widgets)
            }
            Event::Dialog { values, .. } => {
                let (format, quotes) = (selected_value(&values, "format"), checked_value(&values, "quotes"));
                let mark = if quotes { "quotes" } else { "plain" };
                editor.store_data(LAST, Some(format!("{format} {mark}")))?;
                convert(editor, (format, quotes), selected_value(&values, "direction") == 1)
            }
            _ => Ok(()),
        }
    }
}
