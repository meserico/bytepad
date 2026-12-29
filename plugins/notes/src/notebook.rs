use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub name: String,
    pub text: String,
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notebook {
    notes: Vec<Note>,
    selected: usize,
}

impl Notebook {
    pub fn parse(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn current(&self) -> Option<&Note> {
        self.notes.get(self.selected)
    }

    pub fn view(&self) -> (Vec<String>, usize, String) {
        let names = self.notes.iter().map(|note| note.name.clone());
        let text = self.current().map(|note| note.text.clone());
        (names.collect(), self.selected, text.unwrap_or_default())
    }

    pub fn choose(&mut self, index: usize) {
        self.selected = index.min(self.notes.len().saturating_sub(1));
    }

    fn free_name(&self, name: &str, own: Option<usize>) -> String {
        let taken = |name: &str| {
            self.notes
                .iter()
                .enumerate()
                .any(|(index, n)| n.name == name && Some(index) != own)
        };
        let mut free = name.to_owned();
        let mut copy = 1;
        while taken(&free) {
            copy += 1;
            free = format!("{name} {copy}");
        }
        free
    }

    pub fn add(&mut self, name: &str, text: String) {
        let name = self.free_name(name, None);
        self.notes.push(Note { name, text });
        self.selected = self.notes.len() - 1;
    }

    pub fn write(&mut self, text: String, name: &str) -> bool {
        match self.notes.get_mut(self.selected) {
            Some(note) => {
                note.text = text;
                false
            }
            None => {
                self.add(name, text);
                true
            }
        }
    }

    pub fn rename(&mut self, name: &str) {
        let name = self.free_name(name, Some(self.selected));
        if let Some(note) = self.notes.get_mut(self.selected) {
            note.name = name;
        }
    }

    pub fn delete(&mut self) {
        if self.selected < self.notes.len() {
            self.notes.remove(self.selected);
        }
        self.choose(self.selected);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_change_and_survive() {
        let mut book = Notebook::parse("broken");
        book.delete();
        assert!(book.write("é\n".into(), "Note"));
        book.add("Note", "b".into());
        book.rename("Note");
        assert_eq!(book.view(), (vec!["Note".into(), "Note 2".into()], 1, "b".into()));
        book.rename("Note 2");
        assert_eq!(book.current().unwrap().name, "Note 2");
        assert_eq!(Notebook::parse(&book.to_text()), book);
        book.delete();
        assert_eq!(book.current().unwrap().text, "é\n");
        book.choose(9);
        assert!(!book.write("c".into(), "x"));
        assert_eq!(book.view().2, "c");
    }
}
