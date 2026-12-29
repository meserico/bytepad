mod items;
mod pairs;
#[allow(dead_code)]
use bytepad_plugin::helpers as shared;

use bytepad_plugin::{DocumentId, Edit, Editor, Error, Event, Plugin, Selection, register};
use pairs::{Pair, Wanted, find, mirror};
use shared::{Form, fits, indent_of};

const STATE: &str = "options";
const FIND_COST: usize = 700;
const ARRANGE_COST: usize = 1300;
const PAIRS: [(&str, &str); 10] = [
    ("(", ")"),
    ("[", "]"),
    ("{", "}"),
    ("<", ">"),
    ("\"", "\""),
    ("'", "'"),
    ("`", "`"),
    ("«", "»"),
    ("“", "”"),
    ("‘", "’"),
];

#[derive(Default)]
struct Surround;

register!(Surround);

enum Layout {
    Lines { comma: bool },
    Single,
}

impl Plugin for Surround {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } => {
                let document = editor.active()?;
                match id.as_str() {
                    "wrap" => ask(editor, "wrap", editor.tr("wrap_title"), editor.tr("wrap")),
                    "change" => {
                        around(editor, document, Wanted::Surrounding)?;
                        ask(editor, "change", editor.tr("change_title"), editor.tr("change"))
                    }
                    "again" => {
                        let form = Form::load(editor, STATE);
                        if form.is_empty() {
                            return ask(editor, "wrap", editor.tr("wrap_title"), editor.tr("wrap"));
                        }
                        wrap(editor, document, &form)
                    }
                    "remove" => replace(editor, document, "", ""),
                    "select-inside" => choose(editor, document, |pair| pair.inner()),
                    "select-around" => choose(editor, document, |pair| pair.outer()),
                    "split" => arrange(editor, document, Layout::Lines { comma: false }),
                    "split-comma" => arrange(editor, document, Layout::Lines { comma: true }),
                    _ => arrange(editor, document, Layout::Single),
                }
            }
            Event::Dialog { dialog, values } => {
                let form = Form(values);
                form.store(editor, STATE)?;
                let document = editor.active()?;
                if dialog == "wrap" {
                    return wrap(editor, document, &form);
                }
                let (open, close) = delimiters(editor, &form)?;
                replace(editor, document, &open, &close)
            }
            _ => Ok(()),
        }
    }
}

fn ask(editor: &Editor, dialog: &str, title: String, confirm: String) -> Result<(), Error> {
    let form = Form::load(editor, STATE);
    let mut pairs: Vec<String> = PAIRS.iter().map(|(open, close)| format!("{open} {close}")).collect();
    pairs.push(editor.tr("custom"));
    let widgets = vec![
        form.choice("pair", editor.tr("pair"), pairs, 0),
        form.checkbox("spaces", editor.tr("spaces"), false),
        form.input("before", editor.tr("before"), ""),
        form.input("after", editor.tr("after"), ""),
    ];
    editor.show_dialog(dialog, title, confirm, widgets)
}

fn delimiters(editor: &Editor, form: &Form) -> Result<(String, String), Error> {
    let (open, close) = match PAIRS.get(form.selected("pair", 0)) {
        Some((open, close)) => ((*open).to_owned(), (*close).to_owned()),
        None => {
            let (open, close) = (form.text("before", ""), form.text("after", ""));
            if open.is_empty() && close.is_empty() {
                return Err(editor.error("no_text"));
            }
            let close = if close.is_empty() { mirror(&open) } else { close };
            (open, close)
        }
    };
    Ok(match form.checked("spaces", false) {
        true => (open + " ", format!(" {close}")),
        false => (open, close),
    })
}

fn insertion(at: usize, text: String) -> Edit {
    Edit { range: at..at, text }
}

fn wrap(editor: &Editor, document: DocumentId, form: &Form) -> Result<(), Error> {
    let (open, close) = delimiters(editor, form)?;
    let mut edits = Vec::new();
    let mut selections = Vec::new();
    let mut shift = 0;
    for selection in editor.selections(document)? {
        let range = selection.range();
        if range.is_empty() {
            edits.push(insertion(range.start, format!("{open}{close}")));
        } else {
            edits.push(insertion(range.start, open.clone()));
            edits.push(insertion(range.end, close.clone()));
        }
        shift += open.len();
        selections.push(Selection {
            anchor: selection.anchor + shift,
            caret: selection.caret + shift,
        });
        shift += close.len();
    }
    editor.edit(document, edits)?;
    editor.set_selections(document, selections)
}

fn around(editor: &Editor, document: DocumentId, wanted: Wanted) -> Result<Vec<Pair>, Error> {
    let length = editor.info(document)?.length;
    let cost = if wanted == Wanted::Brackets {
        ARRANGE_COST
    } else {
        FIND_COST
    };
    if !fits(length, cost) {
        return Err(editor.error("too_large"));
    }
    let text = editor.text(document)?;
    let most = (1..200).take_while(|count| fits(length, cost * count)).count();
    let mut pairs: Vec<Pair> = Vec::new();
    for selection in editor.selections(document)?.into_iter().take(most) {
        if let Some(pair) = find(&text, selection.range(), wanted)
            && !pairs.contains(&pair)
        {
            pairs.push(pair);
        }
    }
    if pairs.is_empty() {
        Err(editor.error("no_pair"))
    } else {
        Ok(pairs)
    }
}

fn replace(editor: &Editor, document: DocumentId, open: &str, close: &str) -> Result<(), Error> {
    let pairs = around(editor, document, Wanted::Surrounding)?;
    let edits = pairs.into_iter().flat_map(|pair| {
        [(pair.open, open), (pair.close, close)].map(|(range, text)| Edit {
            range,
            text: text.to_owned(),
        })
    });
    editor.edit(document, edits.collect())
}

fn choose(editor: &Editor, document: DocumentId, part: impl Fn(&Pair) -> std::ops::Range<usize>) -> Result<(), Error> {
    let pairs = around(editor, document, Wanted::Larger)?;
    let selections = pairs.iter().map(part).map(|range| Selection {
        anchor: range.start,
        caret: range.end,
    });
    editor.set_selections(document, selections.collect())
}

fn arrange(editor: &Editor, document: DocumentId, layout: Layout) -> Result<(), Error> {
    let indent = editor.info(document)?.indent;
    let unit = if indent.use_spaces {
        " ".repeat(indent.width)
    } else {
        "\t".into()
    };
    let mut pairs = around(editor, document, Wanted::Brackets)?;
    pairs.sort_by_key(|pair| pair.open.start);
    let mut edits = Vec::new();
    let mut done = 0;
    for pair in pairs {
        if pair.open.start < done {
            continue;
        }
        done = pair.close.end;
        let start = editor.line_start(document, editor.line_at(document, pair.open.start)?)?;
        let line = editor.slice(document, start..pair.open.end)?;
        let open = line.chars().next_back().unwrap_or('(');
        let content = editor.slice(document, pair.inner())?;
        let text = match layout {
            Layout::Lines { comma } => items::split(&content, open == '{', indent_of(&line), &unit, comma),
            Layout::Single => items::join(&content, open).ok_or_else(|| editor.error("has_comments"))?,
        };
        if text != content {
            edits.push(Edit {
                range: pair.inner(),
                text,
            });
        }
    }
    if edits.is_empty() {
        Ok(())
    } else {
        editor.edit(document, edits)
    }
}
