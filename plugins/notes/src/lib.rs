mod notebook;

use bytepad_plugin::{Editor, Error, Event, Plugin, Tone, Value, Widget, register, text_value};
use notebook::Notebook;

const PANEL: &str = "notes";
const DATA: &str = "notes";
const MAX_BYTES: usize = 1_000_000;

#[derive(Default)]
struct Notes {
    visible: bool,
    book: Option<Notebook>,
}

register!(Notes);

impl Plugin for Notes {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        if self.book.is_none() {
            self.book = Some(Notebook::parse(&editor.load_data(DATA)?.unwrap_or_default()));
        }
        match event {
            Event::Command { id } => match id.as_str() {
                "new" => self.ask_name(editor, false),
                "save-selection" => self.save_selection(editor),
                "insert" => self.insert(editor),
                _ => {
                    self.visible = !self.visible;
                    if self.visible {
                        self.show(editor)
                    } else {
                        editor.hide_panel(PANEL)
                    }
                }
            },
            Event::Panel { widget, value, .. } => match (widget.as_str(), value) {
                ("text", Value::Text(text)) => {
                    let name = editor.tr("untitled");
                    let created = self.book().write(text, &name);
                    self.store(editor)?;
                    if created { self.show(editor) } else { Ok(()) }
                }
                ("note", Value::Selected(index)) => {
                    self.book().choose(index);
                    self.save(editor)
                }
                ("new", _) => self.ask_name(editor, false),
                ("rename", _) => self.ask_name(editor, true),
                ("insert", _) => self.insert(editor),
                ("delete", _) => self.ask_delete(editor),
                _ => Ok(()),
            },
            Event::Dialog { dialog, values } => {
                let name = text_value(&values, "name").trim().to_owned();
                match dialog.as_str() {
                    "delete" => self.book().delete(),
                    _ if name.is_empty() => return Err(editor.error("need_name")),
                    "rename" => self.book().rename(&name),
                    _ => {
                        self.book().add(&name, String::new());
                        self.visible = true;
                    }
                }
                self.save(editor)
            }
            _ => Ok(()),
        }
    }
}

impl Notes {
    fn book(&mut self) -> &mut Notebook {
        self.book.get_or_insert_default()
    }

    fn store(&mut self, editor: &Editor) -> Result<(), Error> {
        editor.store_data(DATA, Some(self.book().to_text()))
    }

    fn save(&mut self, editor: &Editor) -> Result<(), Error> {
        self.store(editor)?;
        if self.visible { self.show(editor) } else { Ok(()) }
    }

    fn ask_name(&mut self, editor: &Editor, rename: bool) -> Result<(), Error> {
        let current = self.book().current().map(|note| note.name.clone());
        let (dialog, title, confirm, value) = match current.filter(|_| rename) {
            Some(name) => ("rename", editor.tr("rename_title"), editor.tr("rename_confirm"), name),
            None => ("new", editor.tr("new_title"), editor.tr("create"), String::new()),
        };
        let field = Widget::Input {
            id: "name".into(),
            label: editor.tr("title"),
            value,
        };
        editor.show_dialog(dialog, title, confirm, vec![field])
    }

    fn ask_delete(&mut self, editor: &Editor) -> Result<(), Error> {
        let Some(note) = self.book().current() else {
            return Ok(());
        };
        let question = editor.tr_with("confirm_delete", &[("name", &note.name)]);
        let label = editor.tr("delete");
        editor.show_dialog("delete", label.clone(), label, vec![Widget::Label(question)])
    }

    fn insert(&mut self, editor: &Editor) -> Result<(), Error> {
        match self.book().current().filter(|note| !note.text.is_empty()) {
            Some(note) => editor.insert(note.text.as_str()),
            None => Err(editor.error("empty")),
        }
    }

    fn save_selection(&mut self, editor: &Editor) -> Result<(), Error> {
        let document = editor.active()?;
        let selections = editor.selections(document)?;
        if selections
            .iter()
            .map(|selection| selection.range().len())
            .sum::<usize>()
            > MAX_BYTES
        {
            return Err(editor.error("too_large"));
        }
        let mut parts = Vec::new();
        for selection in selections.iter().filter(|selection| !selection.is_empty()) {
            parts.push(editor.slice(document, selection.range())?.replace("\r\n", "\n"));
        }
        if parts.is_empty() {
            return Err(editor.error("nothing_selected"));
        }
        let text = parts.join("\n");
        let first = text
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or_default();
        let name: String = first.chars().take(40).collect();
        let name = if name.is_empty() { editor.tr("untitled") } else { name };
        self.book().add(&name, text);
        self.save(editor)?;
        let saved = self.book().current().map(|note| note.name.clone()).unwrap_or_default();
        editor.notify(editor.tr_with("saved", &[("name", &saved)]), Tone::Success)
    }

    fn show(&mut self, editor: &Editor) -> Result<(), Error> {
        let button = |id: &str, label: String| Widget::Button { id: id.into(), label };
        let (names, selected, text) = self.book().view();
        let mut buttons = vec![button("new", editor.tr("new"))];
        let mut widgets = Vec::new();
        if !names.is_empty() {
            buttons.push(button("rename", editor.tr("rename")));
            buttons.push(button("delete", editor.tr("delete")));
            buttons.push(button("insert", editor.tr("insert")));
            widgets.push(Widget::Choice {
                id: "note".into(),
                label: editor.tr("note"),
                options: names,
                selected,
            });
        }
        widgets.push(Widget::Row(buttons));
        widgets.push(Widget::TextArea {
            id: "text".into(),
            label: editor.tr("text"),
            value: text,
        });
        editor.show_panel(PANEL, editor.tr("name"), widgets)
    }
}
