mod format;
mod scan;
mod xpath;

use bytepad_plugin::{
    Decorations, DocumentId, Edit, Editor, Error, Event, LineTone, Plugin, Selection, Tone, Value, Widget, register,
    text_value,
};
use format::{Style, format, minify};
use scan::{Fault, Problem, Scan, cut, locate, scan};
use std::ops::Range;
use xpath::{Node, Path, Tree, nodes};

const PANEL: &str = "xpath";
const MAX_RESULTS: usize = 5000;
const REFRESH_LIMIT: usize = 512 << 10;
const LIVE_LIMIT: usize = 128 << 10;
const MAX_LENGTH: usize = 8 << 20;
const MAX_RESHAPED: usize = 1_100_000;
const MAX_SEARCHED: usize = 450_000;

#[derive(Default)]
struct XmlTools {
    ready: bool,
    hides_path: bool,
    expression: String,
    results: Option<Results>,
    marked: Option<DocumentId>,
    live: Option<Live>,
}

struct Live {
    document: DocumentId,
    text: String,
    scan: Scan,
    nodes: Vec<Node>,
}

struct Results {
    document: DocumentId,
    context: usize,
    ranges: Vec<Range<usize>>,
}

register!(XmlTools);

impl Plugin for XmlTools {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        self.prepare(editor)?;
        match event {
            Event::Command { id } => match id.as_str() {
                "format" => self.reshape(editor, true),
                "minify" => self.reshape(editor, false),
                "check" => self.check(editor),
                "search" => self.ask(editor),
                _ => self.toggle_path(editor),
            },
            Event::Dialog { values, .. } => {
                self.expression = text_value(&values, "expression").trim().to_owned();
                editor.store_data("expression", Some(self.expression.clone()))?;
                let document = editor.active()?;
                let context = editor.selections(document)?.first().map_or(0, |s| s.caret);
                self.search(editor, document, context)
            }
            Event::Panel {
                value: Value::Selected(index),
                ..
            } => self.go(editor, index),
            Event::TextChanged { document } => {
                self.live = None;
                self.unmark(editor);
                self.refresh(editor, document);
                self.show_path(editor)
            }
            Event::DocumentClosed { document } => {
                if self.results.as_ref().is_some_and(|r| r.document == document) {
                    self.results = None;
                    editor.hide_panel(PANEL)?;
                }
                self.marked = self.marked.filter(|marked| *marked != document);
                self.live = None;
                Ok(())
            }
            Event::SelectionChanged { .. } | Event::DocumentActivated { .. } | Event::LanguageChanged { .. } => {
                self.show_path(editor)
            }
            _ => Ok(()),
        }
    }
}

fn select(editor: &Editor, document: DocumentId, range: Range<usize>) -> Result<(), Error> {
    let selection = Selection {
        anchor: range.start,
        caret: range.end,
    };
    editor.set_selections(document, vec![selection])
}

fn describe(editor: &Editor, fault: &Fault) -> String {
    match fault {
        Fault::Unclosed(name) => editor.tr_with("unclosed", &[("name", name)]),
        Fault::Mismatch { expected, name } => editor.tr_with("mismatch", &[("expected", expected), ("name", name)]),
        Fault::UnexpectedClose(name) => editor.tr_with("unexpected_close", &[("name", name)]),
        Fault::Syntax => editor.tr("syntax"),
        Fault::Unfinished => editor.tr("unfinished"),
        Fault::Quotes => editor.tr("quotes"),
        Fault::Repeated(name) => editor.tr_with("repeated", &[("name", name)]),
        Fault::Entity => editor.tr("entity"),
        Fault::Roots => editor.tr("roots"),
        Fault::Declaration => editor.tr("declaration"),
        Fault::Large => editor.tr("too_large"),
    }
}

fn is_xml(language: &str) -> bool {
    matches!(language, "xml" | "xslt" | "svg")
}

impl XmlTools {
    fn prepare(&mut self, editor: &Editor) -> Result<(), Error> {
        if !std::mem::replace(&mut self.ready, true) {
            self.hides_path = editor.load_data("hides_path")?.is_some();
            self.expression = editor.load_data("expression")?.unwrap_or_default();
        }
        Ok(())
    }

    fn reject(&mut self, editor: &Editor, document: DocumentId, problem: &Problem, shift: usize) -> Error {
        let text = editor.text(document).unwrap_or_default();
        let at = problem.at + shift;
        let (line, column) = locate(&text, at);
        let decorations = Decorations {
            lines: vec![(line, LineTone::Error)],
            ..Decorations::default()
        };
        let _ = select(editor, document, at..at);
        let _ = editor.decorate(document, decorations);
        self.marked = Some(document);
        let problem = describe(editor, &problem.fault);
        let arguments: [(&str, &dyn std::fmt::Display); 3] =
            [("line", &(line + 1)), ("column", &(column + 1)), ("problem", &problem)];
        Error(editor.tr_with("position", &arguments))
    }

    fn unmark(&mut self, editor: &Editor) {
        if let Some(document) = self.marked.take() {
            let _ = editor.decorate(document, Decorations::default());
        }
    }

    fn check(&mut self, editor: &Editor) -> Result<(), Error> {
        self.unmark(editor);
        let document = editor.active()?;
        if editor.info(document)?.length > MAX_LENGTH {
            return Err(editor.error("too_large"));
        }
        match scan(&editor.text(document)?, false).problem {
            Some(problem) => Err(self.reject(editor, document, &problem, 0)),
            None => editor.notify(editor.tr("valid"), Tone::Success),
        }
    }

    fn reshape(&mut self, editor: &Editor, pretty: bool) -> Result<(), Error> {
        self.unmark(editor);
        let document = editor.active()?;
        let info = editor.info(document)?;
        if info.length > MAX_LENGTH {
            return Err(editor.error("too_large"));
        }
        let text = editor.text(document)?;
        let mut ranges: Vec<_> = editor.selections(document)?.iter().map(Selection::range).collect();
        ranges.retain(|range| !range.is_empty());
        let whole = ranges.is_empty();
        if whole {
            ranges.push(0..text.len());
        }
        let unit = match info.indent.use_spaces {
            true => " ".repeat(info.indent.width),
            false => "\t".to_owned(),
        };
        let newline = match info.line_ending.as_str() {
            "crlf" => "\r\n",
            "cr" => "\r",
            _ => "\n",
        };
        let mut edits = Vec::new();
        for range in ranges {
            let Some(chosen) = text.get(range.clone()) else {
                continue;
            };
            let start = match whole {
                true => 0,
                false => range.start + chosen.len() - chosen.trim_start().len(),
            };
            let lead = chosen.len() - chosen.trim_start().len();
            let body = chosen.trim();
            let scan = scan(body, !whole);
            if let Some(problem) = scan.problem {
                return Err(self.reject(editor, document, &problem, range.start + lead));
            }
            if scan.tokens.len() > MAX_RESHAPED {
                return Err(editor.error("too_large"));
            }
            let line = text[..start].rfind(['\n', '\r']).map_or(0, |at| at + 1);
            let base = &text[line..start];
            let base = &base[..base.len() - base.trim_start_matches([' ', '\t']).len()];
            let style = Style {
                unit: &unit,
                newline,
                base,
            };
            let new = match pretty {
                true => format(body, &scan, &style),
                false => minify(body, &scan),
            };
            let from = range.start + lead;
            let range = start..from + body.len();
            if text[range.clone()] != new {
                edits.push(Edit { range, text: new });
            }
        }
        if !edits.is_empty() {
            editor.edit(document, edits)?;
        }
        self.live = None;
        self.refresh(editor, document);
        self.show_path(editor)
    }

    fn ask(&mut self, editor: &Editor) -> Result<(), Error> {
        let widgets = vec![
            Widget::Input {
                id: "expression".into(),
                label: editor.tr("expression"),
                value: self.expression.clone(),
            },
            Widget::Label(editor.tr("hint")),
        ];
        editor.show_dialog("search", editor.tr("xpath"), editor.tr("find"), widgets)
    }

    fn refresh(&mut self, editor: &Editor, document: DocumentId) {
        if let Some(results) = &self.results
            && results.document == document
        {
            if editor.info(document).is_ok_and(|info| info.length > REFRESH_LIMIT) {
                self.results = None;
                let _ = editor.hide_panel(PANEL);
                return;
            }
            let context = results.context;
            let _ = self.list(editor, document, context);
        }
    }

    fn search(&mut self, editor: &Editor, document: DocumentId, context: usize) -> Result<(), Error> {
        self.unmark(editor);
        if let Some(problem) = self.list(editor, document, context)? {
            return Err(self.reject(editor, document, &problem, 0));
        }
        Ok(())
    }

    fn list(&mut self, editor: &Editor, document: DocumentId, context: usize) -> Result<Option<Problem>, Error> {
        let path = Path::parse(&self.expression).map_err(|at| {
            let near: String = self.expression[at..].chars().take(20).collect();
            Error(editor.tr_with("bad_path", &[("text", &near)]))
        })?;
        if editor.info(document)?.length > MAX_LENGTH {
            return Err(editor.error("too_large"));
        }
        let text = editor.text(document)?;
        let scan = scan(&text, false);
        if scan.problem.is_some() {
            return Ok(scan.problem);
        }
        if scan.tokens.len() > MAX_SEARCHED {
            return Err(editor.error("too_large"));
        }
        let tree = Tree::new(&text, &scan);
        let hits = tree.find(&path, tree.element_at(context));
        let count = hits.len();
        let ranges: Vec<_> = hits.into_iter().take(MAX_RESULTS).map(|hit| tree.range(hit)).collect();
        let mut line = 1;
        let mut last = 0;
        let mut items = Vec::with_capacity(ranges.len());
        for range in &ranges {
            line += locate(&text[last..], range.start - last).0;
            last = range.start;
            let shown = cut(text[range.clone()].trim_start(), 120);
            items.push(format!(
                "{line}: {}",
                shown.split_whitespace().collect::<Vec<_>>().join(" ")
            ));
        }
        let widgets = vec![
            Widget::Code(self.expression.clone()),
            Widget::Label(editor.tr_with("found", &[("count", &count)])),
            Widget::List {
                id: "results".into(),
                items,
                selected: None,
            },
        ];
        editor.show_panel(PANEL, editor.tr("xpath"), widgets)?;
        self.results = Some(Results {
            document,
            context,
            ranges,
        });
        Ok(None)
    }

    fn go(&mut self, editor: &Editor, index: usize) -> Result<(), Error> {
        let Some(results) = &self.results else { return Ok(()) };
        let Some(range) = results.ranges.get(index) else {
            return Ok(());
        };
        editor.activate(results.document)?;
        select(editor, results.document, range.clone())?;
        self.show_path(editor)
    }

    fn toggle_path(&mut self, editor: &Editor) -> Result<(), Error> {
        self.hides_path = !self.hides_path;
        editor.store_data("hides_path", self.hides_path.then(|| "1".into()))?;
        self.show_path(editor)
    }

    fn show_path(&mut self, editor: &Editor) -> Result<(), Error> {
        let Ok(document) = editor.active() else { return Ok(()) };
        let info = editor.info(document)?;
        if self.hides_path || !is_xml(&info.language) || info.length > LIVE_LIMIT {
            self.live = None;
            return editor.set_status("");
        }
        if self.live.as_ref().is_none_or(|live| live.document != document) {
            let text = editor.text(document)?;
            let scan = scan(&text, false);
            let nodes = nodes(&text, &scan.tokens);
            self.live = Some(Live {
                document,
                text,
                scan,
                nodes,
            });
        }
        let Some(live) = &mut self.live else { return Ok(()) };
        let caret = editor.selections(document)?.first().map_or(0, |s| match s.is_empty() {
            true => s.caret,
            false => s.range().start + 1,
        });
        let tree = Tree::with(&live.text, &live.scan, std::mem::take(&mut live.nodes));
        let path = tree.path(caret);
        live.nodes = tree.into_nodes();
        let count = path.chars().count();
        editor.set_status(match count > 78 {
            true => format!("…{}", path.chars().skip(count - 77).collect::<String>()),
            false => path,
        })
    }
}
