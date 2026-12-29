mod align;
#[allow(dead_code)]
use bytepad_plugin::helpers as shared;

use align::{Options, Padding, Symbol, best_symbol, block_around, narrow};
use bytepad_plugin::{Editor, Error, Event, Plugin, register};
use shared::{Form, byte_range, changed_lines, fits, selected_lines, split_lines};

const STATE: &str = "options";
const REACH: usize = 5000;
const OTHER: usize = 10;
const COST: usize = 1500;

#[derive(Default)]
struct AlignCode;

register!(AlignCode);

impl Plugin for AlignCode {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } => match id.as_str() {
                "auto" => run(editor, &Form::default()),
                "again" => run(editor, &Form::load(editor, STATE)),
                _ => ask(editor),
            },
            Event::Dialog { values, .. } => {
                let form = Form(values);
                form.store(editor, STATE)?;
                run(editor, &form)
            }
            _ => Ok(()),
        }
    }
}

fn ask(editor: &Editor) -> Result<(), Error> {
    let form = Form::load(editor, STATE);
    let automatic = editor.tr("automatic");
    let mut symbols = vec![automatic.clone()];
    symbols.extend(["=", ":", ",", "=>", "->", "//", "#", "|"].map(String::from));
    symbols.extend([editor.tr("spaces"), editor.tr("other")]);
    let padding = vec![
        automatic.clone(),
        editor.tr("padding_before"),
        editor.tr("padding_after"),
    ];
    let around = vec![
        automatic,
        editor.tr("none"),
        editor.tr("before"),
        editor.tr("after"),
        editor.tr("both"),
    ];
    let widgets = vec![
        form.choice("symbol", editor.tr("symbol"), symbols, 0),
        form.input("custom", editor.tr("custom"), ""),
        form.checkbox("every", editor.tr("every"), false),
        form.choice("padding", editor.tr("padding"), padding, 0),
        form.choice("around", editor.tr("around"), around, 0),
    ];
    editor.show_dialog("align", editor.tr("title"), editor.tr("run"), widgets)
}

fn chosen(editor: &Editor, form: &Form) -> Result<Option<Symbol>, Error> {
    Ok(Some(match form.selected("symbol", 0) {
        1 => Symbol::Equals,
        2 => Symbol::Colon,
        3 => Symbol::Comma,
        4 => Symbol::FatArrow,
        5 => Symbol::ThinArrow,
        6 => Symbol::SlashComment,
        7 => Symbol::HashComment,
        8 => Symbol::Bar,
        9 => Symbol::Spaces,
        OTHER => {
            let text = form.text("custom", "");
            if text.trim().is_empty() {
                return Err(editor.error("no_text"));
            }
            Symbol::Text(text.trim().to_owned())
        }
        _ => return Ok(None),
    }))
}

fn run(editor: &Editor, form: &Form) -> Result<(), Error> {
    let document = editor.active()?;
    let wanted = chosen(editor, form)?;
    let tab = editor.info(document)?.indent.width;
    let mut groups = selected_lines(editor, document)?;
    let alone = groups.len() == 1 && groups[0].len() == 1;
    let mut caret = 0;
    if alone {
        let line = groups[0].start;
        let first = line.saturating_sub(REACH);
        let near = editor.lines(document, first..line + REACH)?;
        let near: Vec<&str> = near.iter().map(String::as_str).collect();
        let block = block_around(&near, line - first);
        caret = line - first - block.start;
        groups[0] = first + block.start..first + block.end;
    }
    let mut total = 0;
    for group in &groups {
        total += byte_range(editor, document, group.clone())?.len();
    }
    if !fits(total, COST) {
        return Err(editor.error("too_large"));
    }
    let mut edits = Vec::new();
    let mut aligned = false;
    for mut group in groups.into_iter().filter(|group| !group.is_empty()) {
        let mut range = byte_range(editor, document, group.clone())?;
        let mut text = editor.slice(document, range.clone())?;
        let lines: Vec<&str> = split_lines(&text).into_iter().map(|(line, _)| line).collect();
        let Some(symbol) = wanted.clone().or_else(|| best_symbol(&lines)) else {
            continue;
        };
        if alone {
            let kept = narrow(&lines, caret, &symbol);
            group = group.start + kept.start..group.start + kept.end;
            range = byte_range(editor, document, group)?;
            text = editor.slice(document, range.clone())?;
        }
        let lines: Vec<&str> = split_lines(&text).into_iter().map(|(line, _)| line).collect();
        let automatic = wanted.is_none() && matches!(symbol, Symbol::Bar | Symbol::Comma);
        let options = Options {
            symbol,
            every: automatic || form.checked("every", false),
            padding: match form.selected("padding", 0) {
                1 => Padding::Before,
                2 => Padding::After,
                _ => Padding::Automatic,
            },
            around: match form.selected("around", 0) {
                1 => Some((false, false)),
                2 => Some((true, false)),
                3 => Some((false, true)),
                4 => Some((true, true)),
                _ => None,
            },
            tab,
        };
        if let Some(result) = align::align(&lines, &options) {
            aligned = true;
            edits.extend(changed_lines(range.start, &text, &result));
        }
    }
    if !aligned {
        return Err(editor.error("nothing"));
    }
    if edits.is_empty() {
        Ok(())
    } else {
        editor.edit(document, edits)
    }
}
