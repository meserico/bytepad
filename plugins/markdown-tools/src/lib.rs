mod blocks;
mod inline;
mod scan;
mod tables;
mod toc;

use bytepad_plugin::{
    DocumentId, Edit, Editor, Error, Event, Plugin, Selection, Tone, Value, Widget, register, selected_value,
    text_value,
};
use inline::Style;
use scan::{Change, Line};

const MAX_ROWS: usize = 1000;
const MAX_COLUMNS: usize = 100;
const MAX_BYTES: usize = 4_000_000;
const MAX_SELECTED: usize = 2_000_000;

#[derive(Default)]
struct MarkdownTools;

register!(MarkdownTools);

impl Plugin for MarkdownTools {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } => command(editor, &id),
            Event::Dialog { dialog, values } if dialog == "toc" => insert_toc(editor, &values),
            Event::Dialog { values, .. } => insert_table(editor, &values),
            _ => Ok(()),
        }
    }
}

struct Page {
    id: DocumentId,
    text: String,
    eol: &'static str,
    selections: Vec<Selection>,
}

impl Page {
    fn read(editor: &Editor) -> Result<Self, Error> {
        let info = editor.info(editor.active()?)?;
        let selections = editor.selections(info.id)?;
        let selected: usize = selections.iter().map(|selection| selection.range().len()).sum();
        if info.length > MAX_BYTES || selected > MAX_SELECTED {
            return Err(editor.error("too_large"));
        }
        Ok(Self {
            id: info.id,
            text: editor.text(info.id)?,
            eol: match info.line_ending.as_str() {
                "crlf" => "\r\n",
                _ => "\n",
            },
            selections,
        })
    }

    fn chosen(&self, lines: &[Line]) -> Vec<usize> {
        let mut chosen = Vec::new();
        for selection in &self.selections {
            let range = selection.range();
            let first = lines
                .partition_point(|line| line.start <= range.start)
                .saturating_sub(1);
            let last = lines
                .partition_point(|line| line.start < range.end)
                .saturating_sub(1)
                .max(first);
            chosen.extend(first.max(chosen.last().map_or(0, |line| line + 1))..=last);
        }
        chosen
    }

    fn apply(&self, editor: &Editor, changes: Vec<Change>) -> Result<(), Error> {
        let edits: Vec<Edit> = changes.into_iter().map(|(range, text)| Edit { range, text }).collect();
        if edits.is_empty() {
            Ok(())
        } else {
            editor.edit(self.id, edits)
        }
    }

    fn insert_block(&self, editor: &Editor, block: &str) -> Result<(), Error> {
        let at = self.selections.first().map_or(0, |selection| selection.range().start);
        let (before, after) = self.text.split_at(at.min(self.text.len()));
        let eol = self.eol;
        let ends = |count: usize| before.is_empty() || before.ends_with(&eol.repeat(count));
        let lead = match () {
            () if ends(2) => "",
            () if ends(1) => eol,
            () => &eol.repeat(2),
        };
        let tail = match () {
            () if after.trim().is_empty() => "",
            () if after.starts_with(eol) => eol,
            () => &eol.repeat(2),
        };
        editor.replace(self.id, at..at, format!("{lead}{block}{tail}"))
    }
}

fn command(editor: &Editor, id: &str) -> Result<(), Error> {
    if id == "insert-table" {
        let field = |id: &str, label: String, value: &str| Widget::Input {
            id: id.into(),
            label,
            value: value.into(),
        };
        let widgets = vec![
            field("columns", editor.tr("columns"), "3"),
            field("rows", editor.tr("rows"), "3"),
        ];
        return editor.show_dialog("table", editor.tr("table_title"), editor.tr("insert"), widgets);
    }
    let page = Page::read(editor)?;
    let lines = || scan::lines(&page.text);
    match id {
        "toc" => match toc::update(&page.text, page.eol) {
            Some((range, new)) if page.text[range.clone()] == new => editor.notify(editor.tr("toc_same"), Tone::Info),
            Some(change) => page.apply(editor, vec![change]),
            None => ask_toc(editor, &page),
        },
        "format-tables" => {
            let changes = tables::format(&page.text, page.eol);
            if changes.is_empty() {
                return editor.notify(editor.tr("no_tables"), Tone::Info);
            }
            page.apply(editor, changes)
        }
        "to-table" => {
            let mut changes = Vec::new();
            for selection in page.selections.iter().filter(|selection| !selection.is_empty()) {
                let text = &page.text[selection.range()];
                let body = text.trim_matches(['\r', '\n']);
                let start = selection.range().start + (text.len() - text.trim_start_matches(['\r', '\n']).len());
                let table = tables::convert(body, page.eol).ok_or_else(|| editor.error("not_a_table"))?;
                changes.push((start..start + body.len(), table));
            }
            if changes.is_empty() {
                return Err(editor.error("not_a_table"));
            }
            page.apply(editor, changes)
        }
        "renumber" => {
            let chosen = page.chosen(&lines());
            let everything = page.selections.iter().all(Selection::is_empty);
            let wanted = |line: usize| everything || chosen.binary_search(&line).is_ok();
            page.apply(editor, blocks::renumber(&page.text, wanted))
        }
        "heading-up" | "heading-down" => {
            let deeper = id == "heading-down";
            page.apply(
                editor,
                blocks::change_heading(&page.text, &page.chosen(&lines()), deeper),
            )
        }
        "task" if page.text.is_empty() => editor.insert("- [ ] "),
        "task" => page.apply(editor, blocks::toggle_task(&page.text, &page.chosen(&lines()))),
        _ => {
            let style = match id {
                "bold" => Style::Bold,
                "italic" => Style::Italic,
                "strike" => Style::Strike,
                _ => Style::Code,
            };
            toggle(editor, &page, style)
        }
    }
}

fn toggle(editor: &Editor, page: &Page, style: Style) -> Result<(), Error> {
    let empty = [Line {
        start: 0,
        text: "",
        code: false,
    }];
    let mut lines = scan::lines(&page.text);
    if page.text.is_empty() || page.text.ends_with('\n') {
        lines.push(Line {
            start: page.text.len(),
            ..empty[0]
        });
    }
    let mut parts = Vec::new();
    for selection in &page.selections {
        let range = selection.range();
        let from = lines
            .partition_point(|line| line.start <= range.start)
            .saturating_sub(1);
        for line in lines[from..].iter().take_while(|line| line.start <= range.end) {
            let start = range.start.saturating_sub(line.start).min(line.text.len());
            let end = range.end.saturating_sub(line.start).min(line.text.len());
            let target = inline::target(line.text, start..end);
            if range.is_empty() || !target.is_empty() {
                parts.push((line, target));
            }
        }
    }
    parts.dedup_by(|b, a| a.0.start == b.0.start && b.1.start <= a.1.end);
    let on = !parts
        .iter()
        .all(|(line, target)| inline::is_on(line.text, target, style));
    let mut shift = 0;
    let mut changes: Vec<Change> = Vec::new();
    let mut selections = Vec::new();
    for (line, target) in parts {
        let (start, length) = match inline::set(line.text, &target, style, on) {
            Some((outer, text, lead)) => {
                let outer = outer.start + line.start..outer.end + line.start;
                if changes.last().is_some_and(|(last, _)| last.end > outer.start) {
                    continue;
                }
                let start = outer.start.saturating_add_signed(shift) + lead;
                let length = text.len() - 2 * lead;
                shift += text.len() as isize - outer.len() as isize;
                changes.push((outer, text));
                (start, length)
            }
            None => ((target.start + line.start).saturating_add_signed(shift), target.len()),
        };
        selections.push(Selection {
            anchor: start,
            caret: start + length,
        });
    }
    if changes.is_empty() {
        return Ok(());
    }
    page.apply(editor, changes)?;
    editor.set_selections(page.id, selections)
}

fn ask_toc(editor: &Editor, page: &Page) -> Result<(), Error> {
    let (from, to) = toc::suggest(&page.text);
    let level = |id: &str, label: String, value: usize| Widget::Choice {
        id: id.into(),
        label,
        options: (1..=6).map(|level| level.to_string()).collect(),
        selected: value - 1,
    };
    let widgets = vec![
        level("from", editor.tr("from_level"), from),
        level("to", editor.tr("to_level"), to),
    ];
    editor.show_dialog("toc", editor.tr("toc_title"), editor.tr("insert"), widgets)
}

fn insert_toc(editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
    let page = Page::read(editor)?;
    let (a, b) = (selected_value(values, "from") + 1, selected_value(values, "to") + 1);
    page.insert_block(editor, &toc::create(&page.text, (a.min(b), a.max(b)), page.eol))
}

fn insert_table(editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
    let number = |id: &str, limit: usize| {
        let number = text_value(values, id).trim().parse::<usize>().ok();
        number.filter(|number| (1..=limit).contains(number))
    };
    let (Some(columns), Some(rows)) = (number("columns", MAX_COLUMNS), number("rows", MAX_ROWS)) else {
        return Err(editor
            .tr_with("table_size", &[("columns", &MAX_COLUMNS), ("rows", &MAX_ROWS)])
            .into());
    };
    let name = editor.tr("column");
    let mut table = vec![(1..=columns).map(|index| format!("{name} {index}")).collect::<Vec<_>>()];
    table.resize(rows + 1, Vec::new());
    let page = Page::read(editor)?;
    page.insert_block(editor, &tables::build(&table, page.eol))
}
