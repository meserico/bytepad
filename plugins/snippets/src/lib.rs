mod library;
mod session;
mod template;
mod time;

use bytepad_plugin::{
    DocumentId, DocumentInfo, Edit, Editor, Error, Event, Plugin, Selection, Value, Widget, register, selected_value,
    text_value,
};
use library::{ANY, Library, Snippet, language_name};
use session::Session;
use std::ops::Range;
use template::{HELP, Layout, Stop, expand};

const PANEL: &str = "snippets";
const DATA: &str = "snippets";
const GUARD: usize = 32;
const MAX_REGION: usize = 1 << 20;

struct Live {
    document: DocumentId,
    region: Range<usize>,
    length: usize,
    guard: String,
    session: Session,
}

#[derive(Default)]
struct Snippets {
    library: Option<Library>,
    live: Option<Live>,
    visible: bool,
    language: usize,
    query: String,
    selected: usize,
    editing: Option<Snippet>,
    choices: Vec<String>,
}

register!(Snippets);

impl Plugin for Snippets {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        if self.library.is_none() {
            let stored = editor.load_data(DATA)?;
            let library = stored.and_then(|text| serde_json::from_str(&text).ok());
            self.library = Some(library.unwrap_or_default());
        }
        match event {
            Event::Command { id } => match id.as_str() {
                "expand" => self.expand(editor),
                "next" => self.step(editor, true),
                "previous" => self.step(editor, false),
                "add" => self.ask(editor, None),
                _ => {
                    self.visible = !self.visible;
                    if self.visible {
                        self.follow_language(editor);
                        self.show(editor)
                    } else {
                        editor.hide_panel(PANEL)
                    }
                }
            },
            Event::TabPressed { back } => self.tab(editor, back),
            Event::Panel { widget, value, .. } => self.on_panel(editor, &widget, value),
            Event::Dialog { dialog, values } => self.on_dialog(editor, &dialog, &values),
            Event::DocumentActivated { .. } | Event::LanguageChanged { .. } if self.visible => {
                self.follow_language(editor);
                self.show(editor)
            }
            Event::TextChanged { document } if self.live.as_ref().is_some_and(|live| live.document == document) => {
                self.synchronize(editor)
            }
            Event::DocumentClosed { document } if self.live.as_ref().is_some_and(|live| live.document == document) => {
                self.live = None;
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

fn guard(editor: &Editor, document: DocumentId, start: usize) -> Result<String, Error> {
    editor.slice(document, start.saturating_sub(GUARD)..start)
}

fn line_of(editor: &Editor, document: DocumentId, at: usize) -> Result<(usize, String), Error> {
    let line = editor.line_at(document, at)?;
    let start = editor.line_start(document, line)?;
    Ok((line, editor.slice(document, start..at)?))
}

fn button(id: &str, label: String) -> Widget {
    Widget::Button { id: id.into(), label }
}

impl Snippets {
    fn library(&mut self) -> &mut Library {
        self.library.get_or_insert_default()
    }

    fn store(&mut self, editor: &Editor) -> Result<(), Error> {
        let text = serde_json::to_string(self.library()).map_err(|error| Error(error.to_string()))?;
        editor.store_data(DATA, Some(text))
    }

    fn tab(&mut self, editor: &Editor, back: bool) -> Result<(), Error> {
        let document = editor.active()?;
        let selections = editor.selections(document)?;
        let Some(selection) = selections.first() else {
            return Ok(());
        };
        if self.live.as_ref().is_some_and(|live| live.document == document) {
            self.synchronize(editor)?;
            let range = selection.range();
            let inside = |live: &Live| live.region.start <= range.start && range.end <= live.region.end;
            if self.live.as_ref().is_some_and(inside) && (back || !self.expands(editor, document, &selections)?) {
                if let Some(live) = self.live.as_mut()
                    && live.session.step(!back)
                {
                    select(editor, live)?;
                    return editor.consume();
                }
                self.live = None;
                return Ok(());
            }
        }
        if !back && self.expands(editor, document, &selections)? {
            self.expand(editor)?;
            return editor.consume();
        }
        Ok(())
    }

    fn expands(&mut self, editor: &Editor, document: DocumentId, selections: &[Selection]) -> Result<bool, Error> {
        let language = editor.info(document)?.language;
        for selection in selections {
            if selection.is_empty()
                && self
                    .library()
                    .find(&language, &line_of(editor, document, selection.caret)?.1)
                    .is_some()
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn expand(&mut self, editor: &Editor) -> Result<(), Error> {
        let document = editor.active()?;
        let info = editor.info(document)?;
        let mut places = Vec::new();
        for selection in editor.selections(document)? {
            let mut range = selection.range();
            let before = if selection.is_empty() {
                line_of(editor, document, range.end)?.1
            } else {
                editor.slice(document, range.clone())?
            };
            if let Some(snippet) = self.library().find(&info.language, &before)
                && (selection.is_empty() || snippet.trigger == before)
            {
                range.start = range.end - snippet.trigger.len();
                places.push((range, snippet.body.clone(), String::new()));
            }
        }
        if places.is_empty() {
            return Err(editor.error("unknown"));
        }
        self.insert(editor, &info, places)
    }

    fn insert(
        &mut self,
        editor: &Editor,
        info: &DocumentInfo,
        places: Vec<(Range<usize>, String, String)>,
    ) -> Result<(), Error> {
        let document = info.id;
        let ending = match info.line_ending.as_str() {
            "crlf" => "\r\n",
            "cr" => "\r",
            _ => "\n",
        };
        let unit = if info.indent.use_spaces {
            " ".repeat(info.indent.width)
        } else {
            "\t".into()
        };
        let now = editor.now()?;
        let (date, clock) = time::split(now.seconds.saturating_add(i64::from(now.offset)));
        let base = info
            .title
            .rsplit_once('.')
            .map_or(info.title.as_str(), |(base, _)| base);
        let mut edits = Vec::new();
        let mut stops: Vec<Stop> = Vec::new();
        let mut shift = 0;
        for (range, body, selected) in places {
            let (line, before) = line_of(editor, document, range.start)?;
            let indent: String = before.chars().take_while(|c| matches!(c, ' ' | '\t')).collect();
            let variable = |name: &str| match name {
                "DATE" => date.clone(),
                "TIME" => clock.clone(),
                "YEAR" => date[..date.len() - 6].to_owned(),
                "MONTH" => date[date.len() - 5..date.len() - 3].to_owned(),
                "DAY" => date[date.len() - 2..].to_owned(),
                "FILE" => info.title.clone(),
                "FILE_BASE" => base.to_owned(),
                "PATH" => info.path.clone().unwrap_or_default(),
                "LINE" => (line + 1).to_string(),
                _ => selected.clone(),
            };
            let layout = Layout {
                indent: &indent,
                unit: &unit,
                line_ending: ending,
            };
            let made = expand(&body, &layout, &variable);
            let start = range.start.saturating_add_signed(shift);
            shift += made.text.len() as isize - range.len() as isize;
            stops.extend(made.stops.into_iter().map(|stop| Stop {
                number: stop.number,
                range: stop.range.start + start..stop.range.end + start,
            }));
            edits.push(Edit { range, text: made.text });
        }
        let (Some(first), Some(last)) = (edits.first(), edits.last()) else {
            return Ok(());
        };
        let region = first.range.start..last.range.end.saturating_add_signed(shift);
        editor.edit(document, edits)?;
        let text = if region.len() <= MAX_REGION {
            editor.slice(document, region.clone())?
        } else {
            String::new()
        };
        for stop in &mut stops {
            stop.range = stop.range.start - region.start..stop.range.end - region.start;
        }
        let session = Session::new(text, stops);
        let tracked = region.len() <= MAX_REGION;
        let live = Live {
            document,
            length: editor.info(document)?.length,
            guard: guard(editor, document, region.start)?,
            region,
            session,
        };
        select(editor, &live)?;
        self.live = tracked.then_some(live);
        Ok(())
    }

    fn synchronize(&mut self, editor: &Editor) -> Result<(), Error> {
        let Some(mut live) = self.live.take() else {
            return Ok(());
        };
        let document = live.document;
        let length = editor.info(document)?.length;
        let delta = length as isize - live.length as isize;
        let moved = live.region.start.saturating_add_signed(delta)..live.region.end.saturating_add_signed(delta);
        for region in [live.region.clone(), moved] {
            if editor.slice(document, region.clone())? == live.session.text
                && guard(editor, document, region.start)? == live.guard
            {
                live.region = region;
                live.length = length;
                self.live = Some(live);
                return Ok(());
            }
        }
        let end = live.region.end.saturating_add_signed(delta);
        if end < live.region.start
            || end - live.region.start > MAX_REGION
            || guard(editor, document, live.region.start)? != live.guard
        {
            return Ok(());
        }
        live.region.end = end;
        live.length = length;
        live.session.update(&editor.slice(document, live.region.clone())?);
        self.live = Some(live);
        Ok(())
    }

    fn step(&mut self, editor: &Editor, forward: bool) -> Result<(), Error> {
        let document = editor.active()?;
        if self.live.as_ref().is_some_and(|live| live.document == document) {
            self.synchronize(editor)?;
        }
        let live = self.live.as_mut().filter(|live| live.document == document);
        if let Some(live) = live
            && live.session.step(forward)
        {
            select(editor, live)
        } else {
            Err(editor.error("no_placeholder"))
        }
    }

    fn follow_language(&mut self, editor: &Editor) {
        let language = current_language(editor);
        self.selected = 0;
        let position = self.library().languages(&language).iter().position(|l| *l == language);
        self.language = position.map_or(0, |index| index + 2);
    }

    fn listed(&mut self, editor: &Editor) -> Vec<Snippet> {
        let language = match self.language {
            0 => None,
            1 => Some(ANY.to_owned()),
            index => self
                .library()
                .languages(&current_language(editor))
                .get(index - 2)
                .cloned(),
        };
        let query = self.query.to_lowercase();
        let all = self.library().all();
        let found = all
            .into_iter()
            .filter(|s| language.as_ref().is_none_or(|language| *language == s.language))
            .filter(|s| s.trigger.to_lowercase().contains(&query) || s.body.to_lowercase().contains(&query));
        found.take(5000).cloned().collect()
    }

    fn show(&mut self, editor: &Editor) -> Result<(), Error> {
        let list = self.listed(editor);
        self.selected = self.selected.min(list.len().saturating_sub(1));
        let languages = self.library().languages(&current_language(editor));
        let mut options = vec![editor.tr("every_language"), editor.tr("any_language")];
        options.extend(languages.iter().map(|id| language_name(id).to_owned()));
        let items = list.iter().map(|s| {
            let preview: Vec<&str> = s.body.split_whitespace().take(12).collect();
            format!("{}   {}", s.trigger, preview.join(" "))
        });
        let mut widgets = vec![
            Widget::Choice {
                id: "language".into(),
                label: editor.tr("language"),
                options,
                selected: self.language,
            },
            Widget::Input {
                id: "query".into(),
                label: editor.tr("search"),
                value: self.query.clone(),
            },
            Widget::Row(vec![
                button("insert", editor.tr("insert")),
                button("new", editor.tr("new")),
                button("edit", editor.tr("edit")),
                button("delete", editor.tr("delete")),
            ]),
            Widget::List {
                id: "list".into(),
                items: items.collect(),
                selected: (!list.is_empty()).then_some(self.selected),
            },
        ];
        if let Some(snippet) = list.get(self.selected) {
            widgets.push(Widget::Separator);
            widgets.push(Widget::Code(snippet.body.replace('\t', "    ")));
        }
        if self.library().has_hidden() {
            widgets.push(button("restore", editor.tr("restore")));
        }
        editor.show_panel(PANEL, editor.tr("name"), widgets)
    }

    fn on_panel(&mut self, editor: &Editor, widget: &str, value: Value) -> Result<(), Error> {
        match (widget, value) {
            ("language", Value::Selected(index)) => (self.language, self.selected) = (index, 0),
            ("query", Value::Text(query)) => (self.query, self.selected) = (query, 0),
            ("list", Value::Selected(index)) => self.selected = index,
            ("restore", _) => {
                self.library().restore();
                self.store(editor)?;
            }
            ("new", _) => return self.ask(editor, None),
            _ => {
                let Some(snippet) = self.listed(editor).get(self.selected).cloned() else {
                    return Err(editor.error("choose"));
                };
                return match widget {
                    "insert" => self.insert_chosen(editor, &snippet),
                    "edit" => self.ask(editor, Some(snippet)),
                    _ => {
                        let question = editor.tr_with("confirm_delete", &[("name", &snippet.trigger)]);
                        self.editing = Some(snippet);
                        let label = editor.tr("delete");
                        editor.show_dialog("delete", label.clone(), label, vec![Widget::Label(question)])
                    }
                };
            }
        }
        self.show(editor)
    }

    fn insert_chosen(&mut self, editor: &Editor, snippet: &Snippet) -> Result<(), Error> {
        let info = editor.info(editor.active()?)?;
        let mut places = Vec::new();
        for selection in editor.selections(info.id)? {
            let selected = editor.slice(info.id, selection.range())?;
            places.push((selection.range(), snippet.body.clone(), selected));
        }
        self.insert(editor, &info, places)
    }

    fn ask(&mut self, editor: &Editor, snippet: Option<Snippet>) -> Result<(), Error> {
        let language = current_language(editor);
        let mut body = String::new();
        if snippet.is_none() {
            let document = editor.active()?;
            if let Some(selection) = editor.selections(document)?.first() {
                let text = editor.slice(document, selection.range())?;
                body = text.replace('\\', "\\\\").replace('$', "\\$").replace('\r', "");
            }
        }
        let title = if snippet.is_some() {
            editor.tr("edit_title")
        } else {
            editor.tr("new_title")
        };
        let known = snippet.as_ref().map_or(language, |s| s.language.clone());
        self.choices = self.library().languages(&known);
        self.choices.insert(0, ANY.into());
        let options = self.choices.iter().map(|id| match id.as_str() {
            ANY => editor.tr("any_language"),
            id => language_name(id).to_owned(),
        });
        let selected = self.choices.iter().position(|id| *id == known).unwrap_or(0);
        let widgets = vec![
            Widget::Choice {
                id: "language".into(),
                label: editor.tr("language"),
                options: options.collect(),
                selected,
            },
            Widget::Input {
                id: "trigger".into(),
                label: editor.tr("trigger"),
                value: snippet.as_ref().map(|s| s.trigger.clone()).unwrap_or_default(),
            },
            Widget::TextArea {
                id: "body".into(),
                label: editor.tr("text"),
                value: snippet.as_ref().map_or(body, |s| s.body.clone()),
            },
            Widget::Label(editor.tr("syntax")),
            Widget::Code(HELP.into()),
        ];
        self.editing = snippet;
        editor.show_dialog("edit", title, editor.tr("save"), widgets)
    }

    fn on_dialog(&mut self, editor: &Editor, dialog: &str, values: &[(String, Value)]) -> Result<(), Error> {
        let old = self.editing.take();
        if dialog == "delete" {
            if let Some(old) = old {
                self.library().remove(&old);
            }
        } else {
            let trigger = text_value(values, "trigger").trim().to_owned();
            let body = text_value(values, "body").replace('\r', "");
            if trigger.is_empty() || trigger.contains(char::is_whitespace) || body.is_empty() {
                return Err(editor.error("need_trigger"));
            }
            let language = self.choices.get(selected_value(values, "language")).cloned();
            let snippet = Snippet {
                language: language.unwrap_or_else(|| ANY.into()),
                trigger,
                body,
            };
            self.library().save(snippet, old.as_ref());
        }
        self.store(editor)?;
        if self.visible { self.show(editor) } else { Ok(()) }
    }
}

fn current_language(editor: &Editor) -> String {
    let info = editor.active().and_then(|document| editor.info(document));
    info.map(|info| info.language).unwrap_or_default()
}

fn select(editor: &Editor, live: &Live) -> Result<(), Error> {
    let start = live.region.start;
    let selections = live.session.ranges().into_iter().map(|range| Selection {
        anchor: range.start + start,
        caret: range.end + start,
    });
    editor.set_selections(live.document, selections.collect())
}
