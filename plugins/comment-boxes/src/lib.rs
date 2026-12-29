mod boxes;
#[allow(dead_code)]
use bytepad_plugin::helpers as shared;
mod syntax;

use boxes::{Align, Existing, Options, Style, damaged, draw, existing, is_comment, reflow, uncomment};
use bytepad_plugin::{DocumentId, Editor, Error, Event, Plugin, register};
use shared::{Form, byte_range, fits, indent_of, line_range, select, split_lines};
use std::ops::Range;
use syntax::{Comment, comment_of};

const REACH: usize = 500;
const COST: usize = 2500;

#[derive(Default)]
struct CommentBoxes;

register!(CommentBoxes);

type Reader = fn(&[&str], usize, Comment, usize) -> Option<Existing>;

struct Context<'a> {
    editor: &'a Editor,
    document: DocumentId,
    comment: Comment,
    tab: usize,
}

impl Plugin for CommentBoxes {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        let document = editor.active()?;
        let info = editor.info(document)?;
        let context = Context {
            editor,
            document,
            comment: comment_of(&info.language),
            tab: info.indent.width,
        };
        match event {
            Event::Command { id } => match id.as_str() {
                "again" => context.draw(&Form::load(editor, "draw")),
                "update" => context.update(),
                "remove" => context.remove(),
                "separator" => {
                    let form = Form::load(editor, "separator");
                    let widgets = vec![
                        form.input("character", editor.tr("character"), "-"),
                        form.input("column", editor.tr("column"), "80"),
                    ];
                    editor.show_dialog("separator", editor.tr("separator_title"), editor.tr("insert"), widgets)
                }
                "wrap" => {
                    let form = Form::load(editor, "wrap");
                    let widgets = vec![form.input("column", editor.tr("column"), "80")];
                    editor.show_dialog("wrap", editor.tr("wrap_title"), editor.tr("wrap"), widgets)
                }
                _ => ask(editor),
            },
            Event::Dialog { dialog, values } => {
                let form = Form(values);
                form.store(editor, &dialog)?;
                match dialog.as_str() {
                    "separator" => context.separator(&form),
                    "wrap" => context.wrap(form.number("column", 80)),
                    _ => context.draw(&form),
                }
            }
            _ => Ok(()),
        }
    }
}

fn ask(editor: &Editor) -> Result<(), Error> {
    let form = Form::load(editor, "draw");
    let shapes = vec![editor.tr("box"), editor.tr("title_line")];
    let styles = vec![
        editor.tr("ascii"),
        editor.tr("single"),
        editor.tr("double"),
        editor.tr("stars"),
    ];
    let places = vec![editor.tr("left"), editor.tr("center"), editor.tr("right")];
    let widgets = vec![
        form.choice("shape", editor.tr("shape"), shapes, 0),
        form.choice("style", editor.tr("style"), styles, 0),
        form.input("width", editor.tr("width"), "80"),
        form.choice("align", editor.tr("align"), places, 0),
    ];
    editor.show_dialog("draw", editor.tr("box_title"), editor.tr("draw"), widgets)
}

fn options(form: &Form, tab: usize) -> Options {
    Options {
        style: match form.selected("style", 0) {
            1 => Style::Single,
            2 => Style::Double,
            3 => Style::Stars,
            _ => Style::Ascii,
        },
        title: form.selected("shape", 0) == 1,
        width: form.number("width", 80).min(1000),
        align: match form.selected("align", 0) {
            1 => Align::Center,
            2 => Align::Right,
            _ => Align::Left,
        },
        tab,
    }
}

impl Context<'_> {
    fn lines(&self) -> Result<Range<usize>, Error> {
        let selection = self
            .editor
            .selections(self.document)?
            .first()
            .copied()
            .unwrap_or_default();
        line_range(self.editor, self.document, selection.range())
    }

    fn find(&self, line: usize, read: Reader) -> Result<Option<Existing>, Error> {
        let first = line.saturating_sub(REACH);
        let near = self.editor.lines(self.document, first..line + REACH)?;
        let near: Vec<&str> = near.iter().map(String::as_str).collect();
        let found = read(&near, line - first, self.comment, self.tab);
        Ok(found.map(|found| Existing {
            lines: found.lines.start + first..found.lines.end + first,
            ..found
        }))
    }

    fn put(&self, lines: Range<usize>, new: &[String]) -> Result<(), Error> {
        let range = byte_range(self.editor, self.document, lines)?;
        let before = self.editor.slice(self.document, range.clone())?;
        let ending = before.len() - before.trim_end_matches(['\n', '\r']).len();
        let ending = split_lines(&before)
            .last()
            .map_or(0, |(_, last)| last.len().min(ending));
        let range = range.start..range.end - ending;
        self.editor.replace(self.document, range.clone(), new.join("\n"))?;
        select(self.editor, self.document, range.start..range.start)
    }

    fn check(&self, lines: &Range<usize>) -> Result<(), Error> {
        let range = byte_range(self.editor, self.document, lines.clone())?;
        if fits(range.len(), COST) {
            Ok(())
        } else {
            Err(self.editor.error("too_large"))
        }
    }

    fn draw(&self, form: &Form) -> Result<(), Error> {
        let options = options(form, self.tab);
        let lines = self.lines()?;
        self.check(&lines)?;
        if let Some(found) = self.find(lines.start, existing)?
            && found.lines.end >= lines.end
        {
            return self.redraw(found, options);
        }
        let texts = self.editor.lines(self.document, lines.clone())?;
        if texts.iter().all(|text| text.trim().is_empty()) {
            return Err(self.editor.error("no_text"));
        }
        let filled = || texts.iter().filter(|text| !text.trim().is_empty());
        let indent = filled()
            .map(|text| indent_of(text))
            .min_by_key(|indent| indent.len())
            .unwrap_or("");
        let commented = filled().all(|text| uncomment(text, self.comment).is_some());
        let body = |text: &String| match uncomment(text, self.comment) {
            Some(body) if commented => body.trim_end().to_owned(),
            _ => text.get(indent.len()..).unwrap_or("").trim_end().to_owned(),
        };
        let bodies: Vec<String> = texts.iter().map(body).collect();
        self.put(lines, &draw(&bodies, indent, self.comment, options))
    }

    fn redraw(&self, found: Existing, options: Options) -> Result<(), Error> {
        let first = self
            .editor
            .lines(self.document, found.lines.start..found.lines.start + 1)?;
        let indent = first.first().map_or("", |line| indent_of(line));
        self.put(found.lines, &draw(&found.texts, indent, self.comment, options))
    }

    fn current(&self) -> Result<Existing, Error> {
        let line = self.lines()?.start;
        let found = match self.find(line, existing)? {
            Some(found) => Some(found),
            None => self.find(line, damaged)?,
        };
        found.ok_or_else(|| self.editor.error("no_box"))
    }

    fn update(&self) -> Result<(), Error> {
        let found = self.current()?;
        let form = Form::load(self.editor, "draw");
        let last = options(&form, self.tab);
        let options = Options {
            style: found.style,
            title: found.title,
            width: if last.width == 0 { 0 } else { found.width },
            ..last
        };
        self.redraw(found, options)
    }

    fn remove(&self) -> Result<(), Error> {
        let found = self.current()?;
        let first = self
            .editor
            .lines(self.document, found.lines.start..found.lines.start + 1)?;
        let indent = first.first().map_or("", |line| indent_of(line));
        let Comment { open, close } = self.comment;
        let plain = found
            .texts
            .iter()
            .map(|text| format!("{indent}{open} {text} {close}").trim_end().to_owned());
        self.put(found.lines, &plain.collect::<Vec<_>>())
    }

    fn separator(&self, form: &Form) -> Result<(), Error> {
        let line = self.lines()?.start;
        let text = self
            .editor
            .lines(self.document, line..line + 1)?
            .pop()
            .unwrap_or_default();
        let character = form.text("character", "-").trim().chars().next().unwrap_or('-');
        let column = form.number("column", 80).min(1000);
        let new = boxes::separator(indent_of(&text), self.comment, character, column, self.tab);
        let start = self.editor.line_start(self.document, line)?;
        if text.trim().is_empty() {
            return self.editor.replace(self.document, start..start + text.len(), new);
        }
        self.editor.replace(self.document, start..start, new + "\n")
    }

    fn wrap(&self, column: usize) -> Result<(), Error> {
        let mut lines = self.lines()?;
        if lines.len() == 1 {
            let first = lines.start.saturating_sub(REACH);
            let near = self.editor.lines(self.document, first..lines.start + REACH)?;
            let at = lines.start - first;
            let commented = near.get(at).is_some_and(|line| is_comment(line, self.comment));
            let belongs = |line: &&String| !line.trim().is_empty() && is_comment(line, self.comment) == commented;
            let above = near[..at.min(near.len())].iter().rev().take_while(belongs).count();
            let below = near[at.min(near.len())..].iter().take_while(belongs).count();
            lines = lines.start - above..(lines.start + below).max(lines.end);
        }
        self.check(&lines)?;
        let texts = self.editor.lines(self.document, lines.clone())?;
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        let new = reflow(&texts, self.comment, column, self.tab);
        if new == texts { Ok(()) } else { self.put(lines, &new) }
    }
}
