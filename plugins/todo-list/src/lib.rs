mod scan;

use bytepad_plugin::{DocumentId, Editor, Error, Event, Plugin, Selection, TreeNode, Value, Widget, register};
use scan::{DEFAULT_TAGS, Item, parse_tags, scan};
use std::collections::HashMap;

const PANEL: &str = "tasks";
const MAX_ROWS: usize = 5000;
const MAX_AT_ONCE: usize = 4 << 20;

#[derive(Default)]
struct TodoList {
    visible: bool,
    typed: String,
    tags: Vec<String>,
    only: Option<usize>,
    found: HashMap<DocumentId, Vec<Item>>,
    rows: Vec<(DocumentId, Option<(usize, usize)>)>,
}

register!(TodoList);

impl Plugin for TodoList {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { .. } if self.visible => {
                *self = Self::default();
                editor.hide_panel(PANEL)
            }
            Event::Command { .. } => {
                self.typed = editor.load_data("tags")?.unwrap_or_else(|| DEFAULT_TAGS.into());
                self.tags = parse_tags(&self.typed);
                self.show(editor)
            }
            _ if !self.visible => Ok(()),
            Event::TextChanged { document } | Event::LanguageChanged { document } => {
                self.found.remove(&document);
                self.show(editor)
            }
            Event::DocumentClosed { document } => {
                self.found.remove(&document);
                self.show(editor)
            }
            Event::DocumentOpened { .. } | Event::DocumentActivated { .. } => self.show(editor),
            Event::Panel { widget, value, .. } => match (widget.as_str(), value) {
                ("tags", Value::Text(text)) => {
                    editor.store_data("tags", Some(text.clone()))?;
                    self.typed = text;
                    let tags = parse_tags(&self.typed);
                    if tags != self.tags {
                        self.tags = tags;
                        self.only = None;
                        self.found.clear();
                    }
                    self.show(editor)
                }
                ("show", Value::Selected(index)) => {
                    self.only = index.checked_sub(1);
                    self.show(editor)
                }
                ("tasks", Value::Selected(row)) => self.go(editor, row),
                _ => Ok(()),
            },
            _ => Ok(()),
        }
    }
}

impl TodoList {
    fn go(&self, editor: &Editor, row: usize) -> Result<(), Error> {
        let Some((document, place)) = self.rows.get(row) else {
            return Ok(());
        };
        editor.activate(*document)?;
        let Some((anchor, caret)) = *place else { return Ok(()) };
        editor.set_selections(*document, vec![Selection { anchor, caret }])
    }

    fn show(&mut self, editor: &Editor) -> Result<(), Error> {
        let documents = editor.documents()?;
        let (mut read, mut skipped) = (0, 0);
        for info in &documents {
            if self.found.contains_key(&info.id) {
                continue;
            }
            if read + info.length > MAX_AT_ONCE {
                skipped += 1;
                continue;
            }
            read += info.length;
            let items = scan(&editor.text(info.id)?, &self.tags, &info.language);
            self.found.insert(info.id, items);
        }
        let mut counts = vec![0usize; self.tags.len()];
        self.found.values().flatten().for_each(|item| counts[item.tag] += 1);
        let total: usize = counts.iter().sum();
        let mut options = vec![editor.tr_with("all", &[("count", &total)])];
        options.extend(
            self.tags
                .iter()
                .zip(&counts)
                .map(|(tag, count)| format!("{tag} ({count})")),
        );
        self.rows.clear();
        let mut nodes = Vec::new();
        for info in &documents {
            let items = self.found.get(&info.id).into_iter().flatten();
            let items: Vec<&Item> = items
                .filter(|item| self.only.is_none_or(|only| only == item.tag))
                .collect();
            if items.is_empty() || nodes.len() >= MAX_ROWS {
                continue;
            }
            nodes.push(TreeNode {
                depth: 0,
                label: info.title.clone(),
                detail: items.len().to_string(),
            });
            self.rows.push((info.id, None));
            for item in items.into_iter().take(MAX_ROWS.saturating_sub(nodes.len())) {
                nodes.push(TreeNode {
                    depth: 1,
                    label: item.text.clone(),
                    detail: (item.line + 1).to_string(),
                });
                self.rows.push((info.id, Some((item.range.start, item.range.end))));
            }
        }
        let note = match nodes.len() {
            0 => editor.tr("none"),
            count if count >= MAX_ROWS => editor.tr_with("partial", &[("count", &count)]),
            _ => String::new(),
        };
        let widgets = vec![
            Widget::Input {
                id: "tags".into(),
                label: editor.tr("tags"),
                value: self.typed.clone(),
            },
            Widget::Choice {
                id: "show".into(),
                label: editor.tr("show"),
                options,
                selected: self.only.map_or(0, |only| only + 1),
            },
            Widget::Row(if note.is_empty() {
                Vec::new()
            } else {
                vec![Widget::Label(note)]
            }),
            Widget::Row(match skipped {
                0 => Vec::new(),
                _ => vec![Widget::Label(editor.tr_with("skipped", &[("count", &skipped)]))],
            }),
            Widget::Tree {
                id: "tasks".into(),
                nodes,
            },
        ];
        editor.show_panel(PANEL, editor.tr("title"), widgets)?;
        self.visible = true;
        Ok(())
    }
}
