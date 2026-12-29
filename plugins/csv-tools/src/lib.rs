mod actions;
mod convert;
mod table;

use actions::{Issue, Order};
use bytepad_plugin::{
    Decorations, DocumentId, Edit, Editor, Error, Event, LineTone, Plugin, Selection, Tone, Value, Widget,
    checked_value, register, selected_value, text_value,
};
use std::{cell::Cell, ops::Range};
use table::{DELIMITERS, MAX_CELLS, Parts, Table, cut, detect};

const TABLE: &str = "table";
const PROBLEMS: &str = "problems";
const MAX_ROWS: usize = 5000;
const MAX_CELLS_SHOWN: usize = 30_000;
const MAX_COLUMNS: usize = 100;
const MAX_CHOICES: usize = 300;
const MAX_LENGTH: usize = 5 << 19;
const MAX_CELLS_CHANGED: usize = 1_000_000;
const MAX_CELLS_CONVERTED: usize = 600_000;

#[derive(Default)]
struct CsvTools {
    ready: bool,
    visible: bool,
    without_header: bool,
    chosen: Option<(DocumentId, u8)>,
    shown: Option<(DocumentId, Vec<Range<usize>>)>,
    problems: Option<(DocumentId, Vec<Range<usize>>)>,
}

struct Source {
    document: DocumentId,
    text: String,
    delimiter: u8,
    scope: Range<usize>,
    names: Vec<String>,
    header: bool,
    parts: Cell<Parts>,
}

impl Source {
    fn table(&self) -> Table<'_> {
        let parts = self.parts.take();
        if !parts.0.is_empty() && self.scope == (0..self.text.len()) {
            return Table::from_parts(&self.text, self.delimiter, parts);
        }
        Table::parse(&self.text[self.scope.clone()], self.delimiter)
    }
}

register!(CsvTools);

impl Plugin for CsvTools {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        if !std::mem::replace(&mut self.ready, true) {
            self.without_header = editor.load_data("without_header")?.is_some();
        }
        match event {
            Event::Command { id } => match id.as_str() {
                "check" => self.check(editor),
                "align" => self.rewrite(editor, |_, table| actions::align(table)),
                "unalign" => self.rewrite(editor, |_, table| actions::unalign(table)),
                "sort" => self.ask_sort(editor),
                "columns" => self.ask_columns(editor),
                "delimiter" => self.ask_delimiter(editor),
                "convert" => self.ask_convert(editor),
                _ if self.visible => {
                    self.visible = false;
                    self.shown = None;
                    editor.hide_panel(TABLE)
                }
                _ => self.show(editor),
            },
            Event::Dialog { dialog, values } => match dialog.as_str() {
                "sort" => self.sort(editor, &values),
                "columns" => self.columns(editor, &values),
                "delimiter" => self.change_delimiter(editor, &values),
                _ => self.convert(editor, &values),
            },
            Event::Panel { panel, widget, value } => self.on_panel(editor, &panel, &widget, value),
            Event::TextChanged { document } => {
                if self.problems.as_ref().is_some_and(|(shown, _)| *shown == document) {
                    self.list_problems(editor, document)?;
                }
                self.refresh(editor)
            }
            Event::DocumentActivated { document } => match &self.shown {
                Some((shown, _)) if *shown == document => Ok(()),
                _ => self.refresh(editor),
            },
            Event::LanguageChanged { .. } => self.refresh(editor),
            Event::DocumentClosed { document } => {
                if self.problems.as_ref().is_some_and(|(shown, _)| *shown == document) {
                    self.problems = None;
                    editor.hide_panel(PROBLEMS)?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

fn read(editor: &Editor, document: DocumentId) -> Result<String, Error> {
    if editor.info(document)?.length > MAX_LENGTH {
        return Err(editor.error("too_large"));
    }
    editor.text(document)
}

fn delimiter_names(editor: &Editor) -> Vec<String> {
    vec![
        editor.tr("comma"),
        editor.tr("semicolon"),
        editor.tr("tab"),
        editor.tr("pipe"),
    ]
}

fn choice(editor: &Editor, id: &str, options: Vec<String>, selected: usize) -> Widget {
    Widget::Choice {
        id: id.into(),
        label: editor.tr(id),
        options,
        selected,
    }
}

fn select(editor: &Editor, document: DocumentId, ranges: impl Iterator<Item = Range<usize>>) -> Result<(), Error> {
    let selections = ranges.map(|range| Selection {
        anchor: range.start,
        caret: range.end,
    });
    editor.set_selections(document, selections.collect())
}

fn whole_lines(text: &str, range: Range<usize>) -> Range<usize> {
    let start = text[..range.start].rfind(['\n', '\r']).map_or(0, |at| at + 1);
    let last = text[range.clone()].trim_end_matches(['\n', '\r']).len() + range.start;
    let end = text[last..].find(['\n', '\r']).map_or(text.len(), |at| last + at);
    start..end
}

impl CsvTools {
    fn delimiter(&self, editor: &Editor, document: DocumentId, text: &str) -> Result<u8, Error> {
        match self.chosen {
            Some((chosen, delimiter)) if chosen == document => Ok(delimiter),
            _ => Ok(detect(text, editor.info(document)?.language == "tsv")),
        }
    }

    fn source(&self, editor: &Editor) -> Result<Source, Error> {
        let document = editor.active()?;
        let text = read(editor, document)?;
        let delimiter = self.delimiter(editor, document, &text)?;
        let table = Table::parse(&text, delimiter);
        if table.records.is_empty() {
            return Err(editor.error("empty"));
        }
        if table.cells() > MAX_CELLS_CHANGED {
            return Err(editor.error("too_large"));
        }
        let first = table.records.first().filter(|_| !self.without_header);
        let names = actions::names(&table, first, |n| editor.tr_with("column", &[("number", &n)]));
        let mut scope = 0..text.len();
        if let [selection] = editor.selections(document)?.as_slice() {
            let range = selection.range();
            let chosen = text.get(range.clone()).unwrap_or_default();
            if chosen.trim_end_matches(['\n', '\r']).contains(['\n', '\r']) {
                scope = whole_lines(&text, range);
            }
        }
        let header = !self.without_header && scope.start == 0;
        let parts = table.into_parts();
        Ok(Source {
            document,
            text,
            delimiter,
            scope,
            names,
            header,
            parts: Cell::new(parts),
        })
    }

    fn caret_column(&self, editor: &Editor, source: &Source) -> Result<usize, Error> {
        let caret = editor.selections(source.document)?.first().map_or(0, |s| s.caret);
        let table = Table::parse(&source.text, source.delimiter);
        let record = table.records.partition_point(|r| r.range.start <= caret).checked_sub(1);
        let fields = record.map_or(&[][..], |index| table.fields(&table.records[index]));
        Ok(fields.partition_point(|field| field.start <= caret).saturating_sub(1))
    }

    fn rewrite(&mut self, editor: &Editor, change: impl Fn(&Source, &Table) -> String) -> Result<(), Error> {
        let source = self.source(editor)?;
        let text = change(&source, &source.table());
        if text != source.text[source.scope.clone()] {
            let range = source.scope.clone();
            editor.edit(source.document, vec![Edit { range, text }])?;
        }
        if self.problems.is_some() {
            self.list_problems(editor, source.document)?;
        }
        self.refresh(editor)
    }

    fn keep_header(&mut self, editor: &Editor, header: bool) -> Result<(), Error> {
        self.without_header = !header;
        editor.store_data("without_header", self.without_header.then(|| "1".into()))
    }

    fn header_box(&self, editor: &Editor) -> Widget {
        Widget::Checkbox {
            id: "header".into(),
            label: editor.tr("header"),
            value: !self.without_header,
        }
    }

    fn refresh(&mut self, editor: &Editor) -> Result<(), Error> {
        if !self.visible {
            return Ok(());
        }
        if editor.info(editor.active()?)?.length > MAX_LENGTH {
            return self.show_nothing(editor);
        }
        self.show(editor)
    }

    fn show_nothing(&mut self, editor: &Editor) -> Result<(), Error> {
        self.shown = None;
        self.visible = true;
        let note = vec![Widget::Label(editor.tr("too_large"))];
        editor.show_panel(TABLE, editor.tr("title"), note)
    }

    fn show(&mut self, editor: &Editor) -> Result<(), Error> {
        let document = editor.active()?;
        let text = read(editor, document)?;
        let delimiter = self.delimiter(editor, document, &text)?;
        let table = Table::parse(&text, delimiter);
        if table.cells() > MAX_CELLS {
            return self.show_nothing(editor);
        }
        let first = table.records.first().filter(|_| !self.without_header);
        let names = actions::names(&table, first, |n| editor.tr_with("column", &[("number", &n)]));
        let width = names.len().min(MAX_COLUMNS);
        let limit = (MAX_CELLS_SHOWN / (width + 1)).min(MAX_ROWS);
        let records = table.records.iter().filter(|r| !table.is_blank(r));
        let records: Vec<_> = records.skip(usize::from(!self.without_header)).collect();
        let rows = records.iter().take(limit).enumerate().map(|(index, record)| {
            let cell = |column| cut(table.value(record, column).trim(), 200).to_owned();
            std::iter::once((index + 1).to_string())
                .chain((0..width).map(cell))
                .collect()
        });
        let columns = std::iter::once(editor.tr("row")).chain(names.iter().take(width).cloned());
        let titles = delimiter_names(editor);
        let place = DELIMITERS.iter().position(|d| *d == delimiter).unwrap_or(0);
        let summary: [(&str, &dyn std::fmt::Display); 3] = [
            ("rows", &records.len()),
            ("columns", &names.len()),
            ("delimiter", &titles[place]),
        ];
        let mut options = vec![editor.tr("auto")];
        options.extend(titles.iter().cloned());
        let selected = if self.chosen.is_some_and(|(chosen, _)| chosen == document) {
            place + 1
        } else {
            0
        };
        let widgets = vec![
            choice(editor, "delimiter", options, selected),
            self.header_box(editor),
            Widget::Label(editor.tr_with("summary", &summary)),
            Widget::Table {
                id: "rows".into(),
                columns: columns.collect(),
                rows: rows.collect(),
            },
        ];
        editor.show_panel(TABLE, editor.tr("title"), widgets)?;
        let places = records.iter().take(limit).map(|r| r.range.clone()).collect();
        self.shown = Some((document, places));
        self.visible = true;
        Ok(())
    }

    fn on_panel(&mut self, editor: &Editor, panel: &str, widget: &str, value: Value) -> Result<(), Error> {
        match (widget, value) {
            ("header", Value::Checked(header)) => {
                self.keep_header(editor, header)?;
                self.show(editor)
            }
            ("delimiter", Value::Selected(index)) => {
                let document = editor.active()?;
                let delimiter = index.checked_sub(1).and_then(|index| DELIMITERS.get(index));
                self.chosen = delimiter.map(|delimiter| (document, *delimiter));
                self.show(editor)
            }
            (_, Value::Selected(index)) => {
                let places = if panel == TABLE { &self.shown } else { &self.problems };
                let Some((document, ranges)) = places else {
                    return Ok(());
                };
                let Some(range) = ranges.get(index) else { return Ok(()) };
                editor.activate(*document)?;
                select(editor, *document, std::iter::once(range.clone()))
            }
            _ => Ok(()),
        }
    }

    fn check(&mut self, editor: &Editor) -> Result<(), Error> {
        if let Some((old, _)) = self.problems.take() {
            let _ = editor.decorate(old, Decorations::default());
        }
        let document = editor.active()?;
        let Some(columns) = self.list_problems(editor, document)? else {
            return Ok(());
        };
        if columns == 0 {
            return Err(editor.error("empty"));
        }
        editor.notify(editor.tr_with("good", &[("columns", &columns)]), Tone::Success)
    }

    fn list_problems(&mut self, editor: &Editor, document: DocumentId) -> Result<Option<usize>, Error> {
        let text = read(editor, document)?;
        let table = Table::parse(&text, self.delimiter(editor, document, &text)?);
        if table.cells() > MAX_CELLS {
            return Err(editor.error("too_large"));
        }
        let columns = table.usual_width();
        let issues = actions::check(&table);
        let line = |index: usize| table.records[index].line;
        let tone = |issue: &Issue| {
            if *issue == Issue::Quotes {
                LineTone::Error
            } else {
                LineTone::Warning
            }
        };
        let decorations = Decorations {
            lines: issues
                .iter()
                .take(20_000)
                .map(|(index, issue)| (line(*index), tone(issue)))
                .collect(),
            ..Decorations::default()
        };
        editor.decorate(document, decorations)?;
        if issues.is_empty() {
            self.problems = None;
            editor.hide_panel(PROBLEMS)?;
            return Ok(Some(columns));
        }
        let shown = &issues[..issues.len().min(MAX_ROWS)];
        let (wrong_count, wrong_quotes) = (editor.tr("wrong_count"), editor.tr("wrong_quotes"));
        let items = shown.iter().map(|(index, issue)| {
            let number = (line(*index) + 1).to_string();
            match issue {
                Issue::Quotes => wrong_quotes.replace("{line}", &number),
                Issue::Columns(found) => wrong_count
                    .replace("{line}", &number)
                    .replace("{found}", &found.to_string())
                    .replace("{columns}", &columns.to_string()),
            }
        });
        let list = Widget::List {
            id: "problems".into(),
            items: items.collect(),
            selected: None,
        };
        editor.show_panel(PROBLEMS, editor.tr("problems"), vec![list])?;
        let places = shown
            .iter()
            .map(|(index, _)| table.records[*index].range.clone())
            .collect();
        self.problems = Some((document, places));
        Ok(None)
    }

    fn ask_sort(&mut self, editor: &Editor) -> Result<(), Error> {
        let source = self.source(editor)?;
        let column = self.caret_column(editor, &source)?;
        let kinds = vec![editor.tr("as_text"), editor.tr("as_numbers")];
        let orders = vec![editor.tr("ascending"), editor.tr("descending")];
        let table = Table::parse(&source.text, source.delimiter);
        let rows = table.records.iter().skip(usize::from(source.header)).take(100);
        let values: Vec<_> = rows
            .map(|r| table.value(r, column))
            .filter(|v| !v.trim().is_empty())
            .collect();
        let numeric = !values.is_empty() && values.iter().all(|value| actions::number(value).is_some());
        let columns = source.names.iter().take(MAX_CHOICES).cloned().collect();
        let widgets = vec![
            Widget::Choice {
                id: "column".into(),
                label: editor.tr("column_label"),
                options: columns,
                selected: column.min(MAX_CHOICES - 1),
            },
            choice(editor, "values", kinds, usize::from(numeric)),
            choice(editor, "order", orders, 0),
            self.header_box(editor),
        ];
        editor.show_dialog("sort", editor.tr("sort_title"), editor.tr("sort"), widgets)
    }

    fn sort(&mut self, editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
        self.keep_header(editor, checked_value(values, "header"))?;
        let order = Order {
            column: selected_value(values, "column"),
            numbers: selected_value(values, "values") == 1,
            descending: selected_value(values, "order") == 1,
        };
        self.rewrite(editor, |source, table| actions::sort(table, &order, source.header))
    }

    fn ask_columns(&mut self, editor: &Editor) -> Result<(), Error> {
        let source = self.source(editor)?;
        let current = self.caret_column(editor, &source)?;
        let actions = vec![editor.tr("select"), editor.tr("extract"), editor.tr("delete")];
        let mut widgets = vec![choice(editor, "action", actions, 0)];
        let names = source.names.into_iter().take(MAX_CHOICES).enumerate();
        widgets.extend(names.map(|(index, label)| Widget::Checkbox {
            id: format!("c{index}"),
            label,
            value: index == current,
        }));
        editor.show_dialog("columns", editor.tr("columns_title"), editor.tr("apply"), widgets)
    }

    fn columns(&mut self, editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
        let chosen: Vec<bool> = (0..MAX_CHOICES)
            .map(|n| checked_value(values, &format!("c{n}")))
            .collect();
        let is_chosen = |column: usize| chosen.get(column).copied().unwrap_or(false);
        if !chosen.contains(&true) {
            return Err(editor.error("no_columns"));
        }
        match selected_value(values, "action") {
            0 => {
                let source = self.source(editor)?;
                let table = source.table();
                let mut ranges = Vec::new();
                for record in &table.records {
                    let fields = table
                        .fields(record)
                        .iter()
                        .enumerate()
                        .filter(|(column, _)| is_chosen(*column));
                    let shift = source.scope.start;
                    ranges.extend(fields.map(|(_, field)| field.start + shift..field.end + shift));
                }
                select(editor, source.document, ranges.into_iter())
            }
            1 => {
                let source = self.source(editor)?;
                let language = if source.delimiter == b'\t' { "tsv" } else { "csv" };
                let text = actions::keep_columns(&source.table(), is_chosen);
                self.open(editor, text, language)
            }
            _ => self.rewrite(editor, |_, table| {
                actions::keep_columns(table, |column| !is_chosen(column))
            }),
        }
    }

    fn open(&mut self, editor: &Editor, text: String, language: &str) -> Result<(), Error> {
        let document = editor.new_document(text, language)?;
        select(editor, document, std::iter::once(0..0))
    }

    fn ask_delimiter(&mut self, editor: &Editor) -> Result<(), Error> {
        let source = self.source(editor)?;
        let place = DELIMITERS.iter().position(|d| *d == source.delimiter).unwrap_or(0);
        let widgets = vec![choice(
            editor,
            "new_delimiter",
            delimiter_names(editor),
            if place == 0 { 1 } else { 0 },
        )];
        editor.show_dialog("delimiter", editor.tr("delimiter"), editor.tr("apply"), widgets)
    }

    fn change_delimiter(&mut self, editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
        let index = selected_value(values, "new_delimiter");
        let delimiter = DELIMITERS.get(index).copied().unwrap_or(b',');
        let mut source = self.source(editor)?;
        source.scope = 0..source.text.len();
        let text = actions::change_delimiter(&source.table(), delimiter);
        let document = source.document;
        if text != source.text {
            let range = source.scope;
            editor.edit(document, vec![Edit { range, text }])?;
        }
        self.chosen = Some((document, delimiter));
        let language = editor.info(document)?.language;
        let wanted = if delimiter == b'\t' { "tsv" } else { "csv" };
        if matches!(language.as_str(), "csv" | "tsv") && language != wanted {
            editor.set_language(document, wanted)?;
        }
        self.refresh(editor)
    }

    fn ask_convert(&mut self, editor: &Editor) -> Result<(), Error> {
        let info = editor.info(editor.active()?)?;
        let stem = info
            .title
            .rsplit_once('.')
            .map_or(info.title.as_str(), |(stem, _)| stem);
        let name: String = stem
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        let formats = vec![editor.tr("json"), editor.tr("markdown"), editor.tr("sql")];
        let last = editor
            .load_data("format")?
            .and_then(|text| text.parse().ok())
            .unwrap_or(0);
        let widgets = vec![
            choice(editor, "format", formats, last),
            self.header_box(editor),
            Widget::Input {
                id: "table_name".into(),
                label: editor.tr("table_name"),
                value: name,
            },
        ];
        editor.show_dialog("convert", editor.tr("convert_title"), editor.tr("apply"), widgets)
    }

    fn convert(&mut self, editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
        let format = selected_value(values, "format");
        editor.store_data("format", Some(format.to_string()))?;
        self.keep_header(editor, checked_value(values, "header"))?;
        let source = self.source(editor)?;
        let table = source.table();
        if table.cells() > MAX_CELLS_CONVERTED {
            return Err(editor.error("too_large"));
        }
        match format {
            0 => {
                let names = (!self.without_header).then_some(source.names.as_slice());
                self.open(editor, convert::json(&table, names, source.header), "json")
            }
            1 => {
                let text = convert::markdown(&table, &source.names, source.header);
                self.open(editor, text, "markdown")
            }
            _ => {
                let target = Some(text_value(values, "table_name").trim()).filter(|name| !name.is_empty());
                let text = convert::sql(&table, &source.names, source.header, target.unwrap_or("data"));
                self.open(editor, text, "sql")
            }
        }
    }
}
