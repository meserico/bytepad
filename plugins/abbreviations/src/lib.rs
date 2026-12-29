mod css;
mod lorem;
mod markup;

use bytepad_plugin::{DocumentInfo, Edit, Editor, Error, Event, Plugin, Selection, Widget, register, text_value};
use markup::{Dialect, Failure, Layout};
use std::ops::Range;

const STYLE_REACH: usize = 1 << 17;
const MAX_BYTES: usize = 400_000;

#[derive(Default)]
struct Abbreviations {
    last: String,
}

register!(Abbreviations);

#[derive(Clone, Copy)]
enum Mode {
    Markup(Dialect),
    Style { semicolon: bool },
}

struct Change {
    range: Range<usize>,
    text: String,
    caret: usize,
}

impl Plugin for Abbreviations {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } if id == "expand" => expand(editor),
            Event::Command { .. } => {
                let field = Widget::Input {
                    id: "abbreviation".into(),
                    label: editor.tr("abbreviation"),
                    value: self.last.clone(),
                };
                let example = Widget::Code("ul>li*>a[href=#]\ndiv.box>p".into());
                editor.show_dialog("wrap", editor.tr("title"), editor.tr("wrap"), vec![field, example])
            }
            Event::Dialog { values, .. } => {
                self.last = text_value(&values, "abbreviation").trim().to_owned();
                wrap(editor, &self.last)
            }
            _ => Ok(()),
        }
    }
}

fn mode(editor: &Editor, info: &DocumentInfo, at: usize) -> Result<Mode, Error> {
    let dialect = match info.language.as_str() {
        "css" | "scss" | "less" => return Ok(Mode::Style { semicolon: true }),
        "sass" | "stylus" => return Ok(Mode::Style { semicolon: false }),
        "jsx" | "tsx" | "javascript" | "typescript" => return Ok(Mode::Markup(Dialect::Jsx)),
        "xml" | "xslt" | "svg" | "ant" | "wsdl" => return Ok(Mode::Markup(Dialect::Xml)),
        _ => Dialect::Html,
    };
    let before = editor
        .slice(info.id, at.saturating_sub(STYLE_REACH)..at)?
        .to_ascii_lowercase();
    let inside = before
        .rfind("<style")
        .is_some_and(|open| before[open..].contains('>') && !before[open..].contains("</style"));
    Ok(if inside {
        Mode::Style { semicolon: true }
    } else {
        Mode::Markup(dialect)
    })
}

fn unit(info: &DocumentInfo) -> String {
    if info.indent.use_spaces {
        " ".repeat(info.indent.width)
    } else {
        "\t".into()
    }
}

fn line_before(editor: &Editor, info: &DocumentInfo, at: usize) -> Result<String, Error> {
    let line = editor.line_at(info.id, at)?;
    editor.slice(info.id, editor.line_start(info.id, line)?..at)
}

fn leading(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

fn explain(editor: &Editor, failure: Failure) -> Error {
    match failure {
        Failure::Invalid => editor.error("invalid"),
        Failure::TooLarge => editor.error("too_large"),
    }
}

fn apply(editor: &Editor, info: &DocumentInfo, changes: Vec<Change>) -> Result<(), Error> {
    let crlf = info.line_ending == "crlf";
    let extra = |text: &str| if crlf { text.matches('\n').count() } else { 0 };
    let mut shift = 0;
    let mut carets = Vec::new();
    for change in &changes {
        let caret =
            change.range.start.saturating_add_signed(shift) + change.caret + extra(&change.text[..change.caret]);
        carets.push(Selection { anchor: caret, caret });
        shift += (change.text.len() + extra(&change.text)) as isize - change.range.len() as isize;
    }
    let edits = changes.into_iter().map(|change| Edit {
        range: change.range,
        text: change.text,
    });
    editor.edit(info.id, edits.collect())?;
    editor.set_selections(info.id, carets)
}

fn expand(editor: &Editor) -> Result<(), Error> {
    let info = editor.info(editor.active()?)?;
    let unit = unit(&info);
    let mut changes = Vec::new();
    let mut failure = editor.error("nothing");
    for selection in editor.selections(info.id)? {
        let range = selection.range();
        let mode = mode(editor, &info, range.start)?;
        let line = line_before(editor, &info, range.end)?;
        let source = if range.len() > MAX_BYTES {
            return Err(editor.error("too_large"));
        } else if !selection.is_empty() {
            editor.slice(info.id, range.clone())?
        } else {
            match mode {
                Mode::Markup(_) => markup::before(&line).to_owned(),
                Mode::Style { .. } => css::before(&line).to_owned(),
            }
        };
        if source.trim().is_empty() {
            continue;
        }
        let indent = leading(&line);
        let made = match mode {
            Mode::Markup(dialect) => {
                let layout = Layout {
                    dialect,
                    indent,
                    unit: &unit,
                };
                markup::expand(source.trim(), None, &layout)
                    .map(|made| (made.text, made.caret))
                    .map_err(|failure| explain(editor, failure))
            }
            Mode::Style { semicolon } => {
                css::expand(source.trim(), semicolon, indent).ok_or_else(|| editor.error("invalid"))
            }
        };
        match made {
            Ok((text, caret)) => changes.push(Change {
                range: if selection.is_empty() {
                    range.end - source.len()..range.end
                } else {
                    range
                },
                caret: caret.unwrap_or(text.len()),
                text,
            }),
            Err(error) => failure = error,
        }
    }
    if changes.is_empty() {
        return Err(failure);
    }
    apply(editor, &info, changes)
}

fn wrap(editor: &Editor, source: &str) -> Result<(), Error> {
    let info = editor.info(editor.active()?)?;
    let dialect = match mode(editor, &info, 0)? {
        Mode::Markup(dialect) => dialect,
        Mode::Style { .. } => Dialect::Html,
    };
    let unit = unit(&info);
    let mut changes: Vec<Change> = Vec::new();
    for selection in editor.selections(info.id)? {
        let mut range = selection.range();
        if range.is_empty() {
            let line = editor.line_at(info.id, range.start)?;
            range.start = editor.line_start(info.id, line)?;
            range.end = editor.line_start(info.id, line + 1)?.max(range.end);
        }
        if changes.last().is_some_and(|last| last.range.end > range.start) {
            continue;
        }
        if range.len() > MAX_BYTES {
            return Err(editor.error("too_large"));
        }
        let text = editor.slice(info.id, range.clone())?;
        let content = text.trim();
        range.start += text.len() - text.trim_start().len();
        range.end = range.start + content.len();
        let line = line_before(editor, &info, range.start)?;
        let indent = leading(&line);
        let lines = content
            .lines()
            .map(|line| line.strip_prefix(indent).unwrap_or(line.trim_start()));
        let content = lines.collect::<Vec<_>>().join("\n");
        let layout = Layout {
            dialect,
            indent,
            unit: &unit,
        };
        let made = markup::expand(source, Some(&content), &layout).map_err(|failure| explain(editor, failure))?;
        changes.push(Change {
            range,
            caret: made.caret.unwrap_or(made.text.len()),
            text: made.text,
        });
    }
    apply(editor, &info, changes)
}
