mod find;

use bytepad_plugin::{Editor, Error, Event, Plugin, Value, Widget, register, selected_value};
use find::{folders, matches, relative, separator, sort};

#[derive(Default)]
struct LinkedFiles {
    found: Vec<String>,
}

register!(LinkedFiles);

impl Plugin for LinkedFiles {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { .. } => self.jump(editor),
            Event::Dialog { values, .. } => self.open(editor, &values),
            _ => Ok(()),
        }
    }
}

impl LinkedFiles {
    fn jump(&mut self, editor: &Editor) -> Result<(), Error> {
        let Some(path) = editor.info(editor.active()?)?.path else {
            return Err(editor.error("unsaved"));
        };
        self.found.clear();
        let slash = separator(&path);
        for folder in folders(&path) {
            let names = editor
                .list_folder(if folder.is_empty() { "/" } else { &folder })
                .unwrap_or_default();
            let linked = names.iter().filter(|name| matches(&path, &folder, name));
            self.found.extend(linked.map(|name| format!("{folder}{slash}{name}")));
        }
        sort(&path, &mut self.found);
        match self.found.as_slice() {
            [] => Err(editor.error("none")),
            [only] => editor.open_file(only.as_str()).map(|_| ()),
            several => {
                let list = Widget::List {
                    id: "file".into(),
                    items: several.iter().map(|found| relative(&path, found).to_owned()).collect(),
                    selected: Some(0),
                };
                editor.show_dialog("files", editor.tr("title"), editor.tr("open"), vec![list])
            }
        }
    }

    fn open(&self, editor: &Editor, values: &[(String, Value)]) -> Result<(), Error> {
        match self.found.get(selected_value(values, "file")) {
            Some(path) => editor.open_file(path.as_str()).map(|_| ()),
            None => Ok(()),
        }
    }
}
