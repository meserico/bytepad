mod json;
mod view;

use bytepad_plugin::{DocumentId, Editor, Error, Event, Plugin, Selection, TreeNode, Value, Widget, register};
use json::{Fault, Parsed, node_at, parse, path};
use view::{MAX_ROWS, detail, label, visible};

const PANEL: &str = "tree";
const MAX_LENGTH: usize = 8 << 20;

#[derive(Default)]
struct JsonViewer {
    visible: bool,
    document: Option<DocumentId>,
    text: String,
    parsed: Parsed,
    filter: String,
    shown: Vec<usize>,
    path: String,
}

register!(JsonViewer);

impl Plugin for JsonViewer {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } if id == "path" => self.locate(editor),
            Event::Command { .. } if self.visible => {
                *self = Self::default();
                editor.hide_panel(PANEL)
            }
            Event::Command { .. } => {
                self.load(editor)?;
                self.show(editor)
            }
            Event::Panel { widget, value, .. } => match (widget.as_str(), value) {
                ("filter", Value::Text(text)) => {
                    self.filter = text;
                    self.show(editor)
                }
                ("go", _) => {
                    let at = self.parsed.problem.map_or(0, |p| p.at);
                    self.select(editor, at, at)
                }
                ("tree", Value::Selected(row)) => self.pick(editor, row),
                _ => Ok(()),
            },
            Event::TextChanged { document } if self.visible && self.document == Some(document) => self.reload(editor),
            Event::DocumentActivated { document } if self.visible && self.document != Some(document) => {
                self.filter.clear();
                self.reload(editor)
            }
            Event::LanguageChanged { .. } if self.visible => self.reload(editor),
            _ => Ok(()),
        }
    }
}

impl JsonViewer {
    fn load(&mut self, editor: &Editor) -> Result<(), Error> {
        let document = editor.active()?;
        let relaxed = editor.info(document)?.language == "json5";
        if editor.info(document)?.length > MAX_LENGTH {
            return Err(editor.error("too_large"));
        }
        self.text = editor.text(document)?;
        self.parsed = parse(&self.text, relaxed);
        self.document = Some(document);
        self.path.clear();
        Ok(())
    }

    fn reload(&mut self, editor: &Editor) -> Result<(), Error> {
        self.load(editor)?;
        self.show(editor)
    }

    fn select(&self, editor: &Editor, anchor: usize, caret: usize) -> Result<(), Error> {
        let Some(document) = self.document else { return Ok(()) };
        editor.activate(document)?;
        editor.set_selections(document, vec![Selection { anchor, caret }])
    }

    fn pick(&mut self, editor: &Editor, row: usize) -> Result<(), Error> {
        let Some(&index) = self.shown.get(row) else {
            return Ok(());
        };
        let range = self.parsed.nodes[index].range.clone();
        self.path = path(&self.text, &self.parsed.nodes, index);
        self.show(editor)?;
        self.select(editor, range.start, range.end)
    }

    fn locate(&mut self, editor: &Editor) -> Result<(), Error> {
        self.load(editor)?;
        let Some(document) = self.document else { return Ok(()) };
        let caret = editor.selections(document)?.first().map_or(0, |s| s.caret);
        let found = node_at(&self.parsed.nodes, caret);
        self.path = found.map_or("$".into(), |index| path(&self.text, &self.parsed.nodes, index));
        self.show(editor)
    }

    fn show(&mut self, editor: &Editor) -> Result<(), Error> {
        let nodes = &self.parsed.nodes;
        self.shown = visible(&self.text, nodes, &self.filter);
        let rows = self.shown.iter().map(|&index| TreeNode {
            depth: nodes[index].depth,
            label: label(&self.text, &nodes[index]),
            detail: detail(&self.text, &nodes[index]),
        });
        let count = nodes.len();
        let shown = self.shown.len();
        let summary = match shown == count {
            true => editor.tr_with("count", &[("count", &count)]),
            false => editor.tr_with("partial", &[("shown", &shown.min(MAX_ROWS)), ("count", &count)]),
        };
        let problem = match self.parsed.problem {
            None => Vec::new(),
            Some(problem) => {
                let (line, column) = view::locate(&self.text, problem.at);
                let text = match problem.fault {
                    Fault::Unexpected => editor.tr("unexpected"),
                    Fault::Unfinished => editor.tr("unfinished"),
                    Fault::Value => editor.tr("bad_value"),
                    Fault::String => editor.tr("bad_string"),
                    Fault::Key => editor.tr("key"),
                    Fault::Colon => editor.tr("colon"),
                    Fault::Comma => editor.tr("comma"),
                    Fault::Large => editor.tr("too_large"),
                };
                let arguments: [(&str, &dyn std::fmt::Display); 3] =
                    [("line", &(line + 1)), ("column", &(column + 1)), ("problem", &text)];
                vec![
                    Widget::Label(editor.tr_with("position", &arguments)),
                    Widget::Button {
                        id: "go".into(),
                        label: editor.tr("go"),
                    },
                ]
            }
        };
        let widgets = vec![
            Widget::Input {
                id: "filter".into(),
                label: editor.tr("filter"),
                value: self.filter.clone(),
            },
            Widget::Row(problem),
            Widget::Code(self.path.clone()),
            Widget::Label(summary),
            Widget::Tree {
                id: "tree".into(),
                nodes: rows.collect(),
            },
        ];
        editor.show_panel(PANEL, editor.tr("title"), widgets)?;
        self.visible = true;
        Ok(())
    }
}
