mod list;
#[allow(dead_code)]
use bytepad_plugin::helpers as shared;

use bytepad_plugin::{Edit, Editor, Error, Event, Plugin, Selection, Widget, register};
use list::{Cleaning, Escape, Style, clean, parse};
use shared::{Form, fits, split_lines};

const STATE: &str = "options";
const BUILD_COST: usize = 600;
const PARSE_COST: usize = 1200;

#[derive(Default)]
struct ListBuilder;

register!(ListBuilder);

impl Plugin for ListBuilder {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } => match id.as_str() {
                "again" => {
                    let form = Form::load(editor, STATE);
                    if form.is_empty() {
                        ask(editor)
                    } else {
                        build(editor, &form)
                    }
                }
                "split" => editor.transform(|text| {
                    if !fits(text.len(), PARSE_COST) {
                        return Err(editor.error("too_large"));
                    }
                    let items = parse(text);
                    if items.is_empty() {
                        return Err(editor.error("nothing"));
                    }
                    let end = if text.ends_with(['\n', '\r']) { "\n" } else { "" };
                    Ok(items.join("\n") + end)
                }),
                _ => ask(editor),
            },
            Event::Dialog { values, .. } => {
                let form = Form(values);
                form.store(editor, STATE)?;
                build(editor, &form)
            }
            _ => Ok(()),
        }
    }
}

fn ask(editor: &Editor) -> Result<(), Error> {
    let form = Form::load(editor, STATE);
    let formats = vec![
        editor.tr("sql"),
        editor.tr("json"),
        editor.tr("python"),
        editor.tr("javascript"),
        editor.tr("csv"),
        editor.tr("custom"),
    ];
    let quotes = vec![editor.tr("none"), "' '".into(), "\" \"".into(), "` `".into()];
    let escapes = vec![editor.tr("backslash"), editor.tr("double")];
    let widgets = vec![
        form.choice("format", editor.tr("format"), formats, 0),
        Widget::Heading(editor.tr("options")),
        form.input("per_line", editor.tr("per_line"), "0"),
        form.checkbox("numbers", editor.tr("numbers"), true),
        form.checkbox("skip_empty", editor.tr("skip_empty"), true),
        form.checkbox("trim", editor.tr("trim"), true),
        form.checkbox("unique", editor.tr("unique"), false),
        form.checkbox("sort", editor.tr("sort"), false),
        form.checkbox("new_document", editor.tr("new_document"), false),
        Widget::Heading(editor.tr("custom_fields")),
        form.choice("quote", editor.tr("quote"), quotes, 1),
        form.choice("escape", editor.tr("escape"), escapes, 0),
        form.input("separator", editor.tr("separator"), ", "),
        form.input("before", editor.tr("before"), ""),
        form.input("after", editor.tr("after"), ""),
        form.input("item_before", editor.tr("item_before"), ""),
        form.input("item_after", editor.tr("item_after"), ""),
    ];
    editor.show_dialog("build", editor.tr("title"), editor.tr("run"), widgets)
}

fn style(form: &Form, indent: String) -> Style {
    let preset = |quote, escape, separator: &str, before: &str, after: &str| Style {
        quote: Some(quote),
        escape,
        bare_numbers: form.checked("numbers", true),
        separator: separator.into(),
        before: before.into(),
        after: after.into(),
        item_before: String::new(),
        item_after: String::new(),
        per_line: form.number("per_line", 0),
        indent: indent.clone(),
    };
    match form.selected("format", 0) {
        0 => preset('\'', Escape::Double, ", ", "IN (", ")"),
        1 => preset('"', Escape::Json, ", ", "[", "]"),
        2 | 3 => preset('\'', Escape::Backslash, ", ", "[", "]"),
        4 => preset('"', Escape::Csv, ",", "", ""),
        _ => {
            let escape = [Escape::Backslash, Escape::Double][form.selected("escape", 0).min(1)];
            Style {
                quote: [None, Some('\''), Some('"'), Some('`')][form.selected("quote", 1).min(3)],
                separator: form.text("separator", ", ").replace("\\t", "\t").replace("\\n", "\n"),
                item_before: form.text("item_before", ""),
                item_after: form.text("item_after", ""),
                ..preset('\'', escape, "", &form.text("before", ""), &form.text("after", ""))
            }
        }
    }
}

fn build(editor: &Editor, form: &Form) -> Result<(), Error> {
    let document = editor.active()?;
    let info = editor.info(document)?;
    let mut ranges: Vec<_> = editor.selections(document)?.iter().map(Selection::range).collect();
    ranges.retain(|range| !range.is_empty());
    if ranges.is_empty() {
        ranges.push(0..info.length);
    }
    if !fits(ranges.iter().map(|range| range.len()).sum(), BUILD_COST) {
        return Err(editor.error("too_large"));
    }
    let mut items = Vec::new();
    let mut ended = false;
    for range in &ranges {
        let text = editor.slice(document, range.clone())?;
        items.extend(split_lines(&text).into_iter().map(|(line, _)| line.to_owned()));
        ended = text.ends_with(['\n', '\r']);
    }
    let how = Cleaning {
        trim: form.checked("trim", true),
        skip_empty: form.checked("skip_empty", true),
        unique: form.checked("unique", false),
        sort: form.checked("sort", false),
    };
    let items = clean(items, &how);
    if items.is_empty() {
        return Err(editor.error("nothing"));
    }
    let indent = match info.indent.use_spaces {
        true => " ".repeat(info.indent.width),
        false => "\t".into(),
    };
    let mut text = style(form, indent).build(&items);
    if ranges.len() > 1 || form.checked("new_document", false) {
        return editor.new_document(text + "\n", "text").map(|_| ());
    }
    if ended {
        text.push('\n');
    }
    let edits = ranges.into_iter().map(|range| Edit {
        range,
        text: text.clone(),
    });
    editor.edit(document, edits.collect())
}
