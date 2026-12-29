mod markup;
#[allow(dead_code)]
use bytepad_plugin::helpers as shared;

use bytepad_plugin::{DocumentId, Edit, Editor, Error, Event, Plugin, Selection, Widget, register, text_value};
use markup::{Mode, Pair, enclosing, is_valid_name, mode_of, scan, split_tag, unclosed};
use shared::{fits, indent_of, select, split_lines};
use std::ops::Range;

const LAST: &str = "tag";
const COST: usize = 700;

#[derive(Default)]
struct HtmlTags;

register!(HtmlTags);

impl Plugin for HtmlTags {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } => {
                let document = editor.active()?;
                let mode = mode_of(&editor.info(document)?.language);
                if id != "wrap" && !fits(editor.info(document)?.length, COST) {
                    return Err(editor.error("too_large"));
                }
                match id.as_str() {
                    "matching" => go_to_matching(editor, document, mode),
                    "select" => select(editor, document, pair(editor, document, mode, false)?.outer()),
                    "select-content" => select(editor, document, pair(editor, document, mode, true)?.inner()),
                    "rename" => {
                        let name = pair(editor, document, mode, false)?.open.name;
                        let name = editor.slice(document, name)?;
                        let field = input(editor.tr("tag_name"), name);
                        editor.show_dialog("rename", editor.tr("rename_title"), editor.tr("rename"), vec![field])
                    }
                    "wrap" => {
                        let last = editor.load_data(LAST)?.unwrap_or_else(|| "div".into());
                        let field = input(editor.tr("tag"), last);
                        editor.show_dialog("wrap", editor.tr("wrap_title"), editor.tr("wrap"), vec![field])
                    }
                    "remove" => remove(editor, document, mode),
                    "close" => {
                        let caret = selection(editor, document)?.end;
                        let name = unclosed(&editor.slice(document, 0..caret)?, mode);
                        let name = name.ok_or_else(|| editor.error("no_open"))?;
                        let tag = format!("</{name}>");
                        editor.replace(document, caret..caret, tag.as_str())?;
                        select(editor, document, caret + tag.len()..caret + tag.len())
                    }
                    "sort" => editor.transform(|text| Ok(markup::sort_attributes(text, mode))),
                    "strip" => editor.transform(|text| Ok(markup::strip(text, mode))),
                    _ => Ok(()),
                }
            }
            Event::Dialog { dialog, values } => {
                let document = editor.active()?;
                let tag = text_value(&values, "tag").trim();
                if dialog == "wrap" {
                    return wrap(editor, document, tag);
                }
                let mode = mode_of(&editor.info(document)?.language);
                if !is_valid_name(tag) {
                    return Err(editor.error("bad_name"));
                }
                let Pair { open, close } = pair(editor, document, mode, false)?;
                let edits = [open.name, close.name].map(|range| Edit {
                    range,
                    text: tag.to_owned(),
                });
                editor.edit(document, edits.into())
            }
            _ => Ok(()),
        }
    }
}

fn input(label: String, value: String) -> Widget {
    Widget::Input {
        id: "tag".into(),
        label,
        value,
    }
}

fn selection(editor: &Editor, document: DocumentId) -> Result<Range<usize>, Error> {
    Ok(editor.selections(document)?.first().map_or(0..0, Selection::range))
}

fn pair(editor: &Editor, document: DocumentId, mode: Mode, inner: bool) -> Result<Pair, Error> {
    let selection = selection(editor, document)?;
    enclosing(&editor.text(document)?, mode, &selection, inner).ok_or_else(|| editor.error("no_pair"))
}

fn go_to_matching(editor: &Editor, document: DocumentId, mode: Mode) -> Result<(), Error> {
    let caret = editor.selections(document)?.first().map_or(0, |s| s.caret);
    let text = editor.text(document)?;
    let on = scan(&text, mode)
        .into_iter()
        .find(|t| t.range.start <= caret && caret < t.range.end);
    let at = on.map_or(caret, |token| token.range.start + 1);
    let found = enclosing(&text, mode, &(at..at), false).ok_or_else(|| editor.error("no_pair"))?;
    let on_open = found.open.range.contains(&caret);
    let to = if on_open {
        found.close.range.start
    } else {
        found.open.range.start
    };
    select(editor, document, to..to)
}

fn remove(editor: &Editor, document: DocumentId, mode: Mode) -> Result<(), Error> {
    let found = pair(editor, document, mode, false)?;
    let text = editor.text(document)?;
    let edits = [found.open.range, found.close.range].map(|range| Edit {
        range: whole_line(&text, range),
        text: String::new(),
    });
    editor.edit(document, edits.into())
}

fn whole_line(text: &str, range: Range<usize>) -> Range<usize> {
    let blank = [' ', '\t'];
    let before = text[..range.start].trim_end_matches(blank);
    let after = text[range.end..].trim_start_matches(blank);
    let ending = ["\r\n", "\n", "\r"]
        .into_iter()
        .find(|ending| after.starts_with(ending));
    match ending {
        Some(ending) if before.is_empty() || before.ends_with(['\n', '\r']) => {
            before.len()..text.len() - after.len() + ending.len()
        }
        _ => range,
    }
}

fn wrap(editor: &Editor, document: DocumentId, input: &str) -> Result<(), Error> {
    let (name, inside) = split_tag(input).ok_or_else(|| editor.error("bad_name"))?;
    editor.store_data(LAST, Some(inside.to_owned()))?;
    let info = editor.info(document)?;
    let unit = match info.indent.use_spaces {
        true => " ".repeat(info.indent.width),
        false => "\t".into(),
    };
    let (open, close) = (format!("<{inside}>"), format!("</{name}>"));
    let ending = match info.line_ending.as_str() {
        "crlf" => "\r\n",
        "cr" => "\r",
        _ => "\n",
    };
    let mut edits = Vec::new();
    let mut selections = Vec::new();
    let mut shift = 0isize;
    for selection in editor.selections(document)? {
        let mut range = selection.range();
        let text = editor.slice(document, range.clone())?;
        let first = editor.line_start(document, editor.line_at(document, range.start)?)?;
        let lead = editor.slice(document, first..range.start)?;
        let block = text.contains(['\n', '\r']) && lead.trim().is_empty();
        if block {
            range.start = first;
        }
        let start = range.start.saturating_add_signed(shift);
        let (new, selected) = if block {
            let new = wrap_lines(&(lead + &text), &open, &close, &unit, ending);
            let all = start..start + new.len();
            (new, all)
        } else {
            let inner = start + open.len();
            (format!("{open}{text}{close}"), inner..inner + text.len())
        };
        shift += new.len() as isize - range.len() as isize;
        selections.push(Selection {
            anchor: selected.start,
            caret: selected.end,
        });
        edits.push(Edit { range, text: new });
    }
    editor.edit(document, edits)?;
    editor.set_selections(document, selections)
}

fn wrap_lines(text: &str, open: &str, close: &str, unit: &str, ending: &str) -> String {
    let lines = split_lines(text);
    let filled = lines.iter().map(|(line, _)| *line).find(|line| !line.trim().is_empty());
    let base = indent_of(filled.unwrap_or(""));
    let mut new = format!("{base}{open}{ending}");
    for (line, _) in &lines {
        if !line.trim().is_empty() {
            new.extend([unit, line]);
        }
        new.push_str(ending);
    }
    new.extend([base, close]);
    if text.ends_with(['\n', '\r']) {
        new.push_str(ending);
    }
    new
}
