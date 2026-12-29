mod engine;
#[allow(dead_code)]
use bytepad_plugin::helpers as shared;

use bytepad_plugin::{DocumentId, Edit, Editor, Error, Event, Plugin, Tone, Value, Widget, register};
use engine::{Match, Options, Pair, find_all, parse_pairs, pattern_cost, write_pairs};
use shared::{Form, fits};
use std::{collections::BTreeMap, ops::Range};

const PANEL: &str = "pairs";
const MARK: u8 = 3;
const MAX_PAIRS: usize = 5000;
const IMPORT_COST: usize = 400;

#[derive(Default)]
struct MultiReplace {
    ready: bool,
    visible: bool,
    pairs: Vec<Pair>,
    current: usize,
    options: Form,
    lists: BTreeMap<String, Vec<Pair>>,
    counts: Vec<usize>,
    message: String,
}

register!(MultiReplace);

enum Job {
    Replace,
    Count,
    Mark,
}

struct Target {
    document: DocumentId,
    ranges: Vec<Range<usize>>,
}

struct Hits {
    document: DocumentId,
    matches: Vec<Match>,
}

impl Plugin for MultiReplace {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        self.prepare(editor);
        match event {
            Event::Command { id } => match id.as_str() {
                "replace" => self.run(editor, Job::Replace),
                "count" => self.run(editor, Job::Count),
                _ if self.visible => {
                    self.visible = false;
                    editor.hide_panel(PANEL)
                }
                _ => {
                    self.visible = true;
                    self.show(editor)
                }
            },
            Event::Panel { widget, value, .. } => self.handle(editor, &widget, value),
            _ => Ok(()),
        }
    }
}

fn read<T: serde::de::DeserializeOwned + Default>(editor: &Editor, key: &str) -> T {
    let stored = editor.load_data(key).ok().flatten();
    stored
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

impl MultiReplace {
    fn prepare(&mut self, editor: &Editor) {
        if !self.ready {
            self.ready = true;
            self.pairs = read(editor, "pairs");
            self.lists = read(editor, "lists");
            self.options = Form::load(editor, "options");
        }
        if self.pairs.is_empty() {
            self.pairs.push(Pair::default());
        }
        self.current = self.current.min(self.pairs.len() - 1);
    }

    fn store(&self, editor: &Editor) -> Result<(), Error> {
        editor.store_data("pairs", serde_json::to_string(&self.pairs).ok())?;
        self.options.store(editor, "options")
    }

    fn set_option(&mut self, id: &str, value: Value) {
        self.options.0.retain(|(name, _)| name != id);
        self.options.0.push((id.to_owned(), value));
    }

    fn handle(&mut self, editor: &Editor, widget: &str, value: Value) -> Result<(), Error> {
        match (widget, value) {
            ("list", Value::Selected(index)) => {
                self.current = index.min(self.pairs.len() - 1);
                return self.show(editor);
            }
            ("find", Value::Text(text)) => {
                self.pairs[self.current].0 = text;
                self.counts.clear();
            }
            ("with", Value::Text(text)) => self.pairs[self.current].1 = text,
            ("saved", value) => {
                let name = match value {
                    Value::Selected(index) => self.lists.keys().nth(index).cloned(),
                    _ => None,
                };
                self.set_option("list_name", Value::Text(name.unwrap_or_default()));
            }
            (id, value @ (Value::Text(_) | Value::Checked(_) | Value::Selected(_))) => {
                self.set_option(id, value);
                self.counts.clear();
            }
            (id, Value::Clicked) => return self.press(editor, id),
        }
        self.store(editor)?;
        self.show(editor)
    }

    fn press(&mut self, editor: &Editor, id: &str) -> Result<(), Error> {
        let name = self.options.text("list_name", "").trim().to_owned();
        match id {
            "replace" => return self.run(editor, Job::Replace),
            "count" => return self.run(editor, Job::Count),
            "mark" => return self.run(editor, Job::Mark),
            "unmark" => {
                for document in editor.documents()? {
                    editor.clear_marks(document.id, MARK)?;
                }
                return Ok(());
            }
            "export" => {
                editor.new_document(write_pairs(&self.pairs), "tsv")?;
                return Ok(());
            }
            "add" if self.pairs.len() < MAX_PAIRS => {
                self.current += 1;
                self.pairs.insert(self.current, Pair::default());
            }
            "remove" => {
                self.pairs.remove(self.current);
            }
            "up" if self.current > 0 => {
                self.pairs.swap(self.current, self.current - 1);
                self.current -= 1;
            }
            "down" if self.current + 1 < self.pairs.len() => {
                self.pairs.swap(self.current, self.current + 1);
                self.current += 1;
            }
            "clear" => self.pairs.clear(),
            "import" => {
                let document = editor.active()?;
                if !fits(editor.info(document)?.length, IMPORT_COST) {
                    return Err(editor.error("too_large"));
                }
                let mut pairs = parse_pairs(&editor.text(document)?);
                if pairs.is_empty() {
                    return Err(editor.error("no_pairs"));
                }
                pairs.truncate(MAX_PAIRS);
                self.pairs = pairs;
                self.current = 0;
            }
            "save" | "load" | "delete" if name.is_empty() => return Err(editor.error("no_name")),
            "save" => {
                self.lists.insert(name, self.pairs.clone());
                editor.store_data("lists", serde_json::to_string(&self.lists).ok())?;
            }
            "load" => {
                if let Some(pairs) = self.lists.get(&name) {
                    self.pairs = pairs.clone();
                    self.current = 0;
                }
            }
            "delete" => {
                self.lists.remove(&name);
                editor.store_data("lists", serde_json::to_string(&self.lists).ok())?;
            }
            _ => {}
        }
        self.counts.clear();
        self.message.clear();
        self.prepare(editor);
        self.store(editor)?;
        self.show(editor)
    }

    fn show(&self, editor: &Editor) -> Result<(), Error> {
        let items = self
            .pairs
            .iter()
            .enumerate()
            .take(MAX_PAIRS)
            .map(|(index, (find, with))| {
                let count = self
                    .counts
                    .get(index)
                    .map(|count| format!("  ({count})"))
                    .unwrap_or_default();
                format!("{find}  →  {with}{count}")
            });
        let button = |id: &str, label: String| Widget::Button { id: id.into(), label };
        let input = |id: &str, label: String, value: &str| Widget::Input {
            id: id.into(),
            label,
            value: value.to_owned(),
        };
        let (find, with) = &self.pairs[self.current];
        let priority = vec![editor.tr("longest"), editor.tr("order")];
        let scope = vec![editor.tr("document"), editor.tr("selection"), editor.tr("all")];
        let name = self.options.text("list_name", "");
        let mut widgets = vec![
            input("find", editor.tr("find"), find),
            input("with", editor.tr("with"), with),
            Widget::Row(vec![
                button("add", editor.tr("add")),
                button("remove", editor.tr("remove")),
                button("up", editor.tr("up")),
                button("down", editor.tr("down")),
            ]),
            Widget::List {
                id: "list".into(),
                items: items.collect(),
                selected: Some(self.current),
            },
            Widget::Separator,
            self.options.checkbox("match_case", editor.tr("match_case"), false),
            self.options.checkbox("whole_word", editor.tr("whole_word"), false),
            self.options.checkbox("regex", editor.tr("regex"), false),
            self.options.choice("priority", editor.tr("priority"), priority, 0),
            self.options.choice("scope", editor.tr("scope"), scope, 0),
            Widget::Row(vec![
                button("replace", editor.tr("replace")),
                button("count", editor.tr("count")),
                button("mark", editor.tr("mark")),
                button("unmark", editor.tr("unmark")),
            ]),
            Widget::Label(self.message.clone()),
            Widget::Separator,
            Widget::Heading(editor.tr("saved")),
        ];
        if !self.lists.is_empty() {
            widgets.push(Widget::List {
                id: "saved".into(),
                items: self.lists.keys().cloned().collect(),
                selected: self.lists.keys().position(|key| *key == name.trim()),
            });
        }
        widgets.extend([
            input("list_name", editor.tr("list_name"), &name),
            Widget::Row(vec![
                button("save", editor.tr("save")),
                button("load", editor.tr("load")),
                button("delete", editor.tr("delete")),
            ]),
            Widget::Row(vec![
                button("import", editor.tr("import")),
                button("export", editor.tr("export")),
                button("clear", editor.tr("clear")),
            ]),
        ]);
        editor.show_panel(PANEL, editor.tr("name"), widgets)
    }

    fn targets(&self, editor: &Editor) -> Result<Vec<Target>, Error> {
        let active = editor.active()?;
        let whole = |document, length| Target {
            document,
            ranges: std::iter::once(0..length).collect(),
        };
        Ok(match self.options.selected("scope", 0) {
            1 => {
                let selections = editor.selections(active)?;
                let ranges: Vec<_> = selections.iter().map(|s| s.range()).filter(|r| !r.is_empty()).collect();
                if ranges.is_empty() {
                    return Err(editor.error("no_selection"));
                }
                vec![Target {
                    document: active,
                    ranges,
                }]
            }
            2 => {
                let documents = editor.documents()?.into_iter().filter(|info| !info.read_only);
                documents.map(|info| whole(info.id, info.length)).collect()
            }
            _ => vec![whole(active, editor.info(active)?.length)],
        })
    }

    fn search(&self, editor: &Editor) -> Result<Vec<Hits>, Error> {
        let options = Options {
            match_case: self.options.checked("match_case", false),
            whole_word: self.options.checked("whole_word", false),
            regex: self.options.checked("regex", false),
            list_order: self.options.selected("priority", 0) == 1,
        };
        let filled = || self.pairs.iter().filter(|pair| !pair.0.is_empty());
        if filled().next().is_none() {
            return Err(editor.error("empty"));
        }
        let cost = match options.regex {
            true => 500 + filled().map(|pair| pattern_cost(&pair.0)).sum::<usize>(),
            false => 800,
        };
        let targets = self.targets(editor)?;
        let mut total = 0;
        for Target { document, .. } in &targets {
            total += editor.info(*document)?.length;
        }
        if !fits(total, cost) {
            return Err(editor.error("too_large"));
        }
        let mut hits = Vec::new();
        for Target { document, ranges } in targets {
            let text = editor.text(document)?;
            let mut matches = Vec::new();
            for range in ranges {
                let found = find_all(&text, range, &self.pairs, options);
                matches.extend(found.map_err(|text| Error(editor.tr_with("bad_pattern", &[("text", &text)])))?);
            }
            hits.push(Hits { document, matches });
        }
        Ok(hits)
    }

    fn run(&mut self, editor: &Editor, job: Job) -> Result<(), Error> {
        let hits = self.search(editor)?;
        self.counts = vec![0; self.pairs.len()];
        let mut total = 0;
        for Hits { document, matches } in hits {
            total += matches.len();
            matches.iter().for_each(|found| self.counts[found.pair] += 1);
            match job {
                Job::Count => {}
                Job::Mark => {
                    editor.clear_marks(document, MARK)?;
                    let ranges = matches
                        .into_iter()
                        .map(|found| found.range)
                        .filter(|range| !range.is_empty());
                    editor.mark(document, MARK, ranges.collect())?;
                }
                Job::Replace if matches.is_empty() => {}
                Job::Replace => {
                    let edits = matches
                        .into_iter()
                        .map(|Match { range, text, .. }| Edit { range, text });
                    editor.edit(document, edits.collect())?;
                }
            }
        }
        let count: &[(&str, &dyn std::fmt::Display)] = &[("count", &total)];
        self.message = match job {
            Job::Replace => editor.tr_with("replaced", count),
            _ => editor.tr_with("found", count),
        };
        if self.visible {
            return self.show(editor);
        }
        editor.notify(self.message.clone(), if total > 0 { Tone::Success } else { Tone::Info })
    }
}
