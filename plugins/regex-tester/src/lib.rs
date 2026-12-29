use bytepad_plugin::{
    Decorations, DocumentId, Edit, Editor, Error, Event, LineTone, Plugin, Selection, Value, Widget, register,
};
use regex_lite::{Regex, RegexBuilder};
use std::ops::Range;

const PANEL: &str = "regex";
const SHOWN: usize = 1000;
const LIMIT: usize = 20_000;
const FLAGS: [&str; 3] = ["ignore_case", "multi_line", "dot_all"];

#[derive(Default)]
struct Tester {
    visible: bool,
    pattern: String,
    replacement: String,
    flags: [bool; 3],
    found: Vec<Range<usize>>,
    decorated: Option<DocumentId>,
}

register!(Tester);

impl Plugin for Tester {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { .. } => self.toggle(editor),
            Event::Panel { widget, value, .. } => self.change(editor, &widget, value),
            Event::DocumentActivated { .. } | Event::TextChanged { .. } if self.visible => self.refresh(editor),
            _ => Ok(()),
        }
    }
}

fn build(pattern: &str, [ignore_case, multi_line, dot_all]: [bool; 3]) -> Result<Regex, String> {
    let mut builder = RegexBuilder::new(pattern);
    builder
        .case_insensitive(ignore_case)
        .multi_line(multi_line)
        .dot_matches_new_line(dot_all);
    builder.build().map_err(|error| error.to_string())
}

struct Match {
    range: Range<usize>,
    line: usize,
    groups: Vec<String>,
}

fn search(regex: &Regex, text: &str) -> Vec<Match> {
    let (mut line, mut from) = (0, 0);
    let found = regex.captures_iter(text).take(LIMIT).map(|captures| {
        let range = captures.get(0).map_or(0..0, |m| m.range());
        line += text[from..range.start].matches('\n').count();
        from = range.start;
        let groups = captures
            .iter()
            .skip(1)
            .map(|g| g.map_or(String::new(), |g| g.as_str().to_owned()));
        Match {
            range,
            line,
            groups: groups.collect(),
        }
    });
    found.collect()
}

impl Tester {
    fn toggle(&mut self, editor: &Editor) -> Result<(), Error> {
        self.visible = !self.visible;
        if !self.visible {
            self.undecorate(editor);
            return editor.hide_panel(PANEL);
        }
        let document = editor.active()?;
        if let Some(selection) = editor.selections(document)?.first().filter(|s| !s.is_empty()) {
            let text = editor.slice(document, selection.range())?;
            if self.pattern.is_empty() && !text.contains('\n') && text.len() < 200 {
                self.pattern = regex_lite::escape(&text);
            }
        }
        self.refresh(editor)
    }

    fn change(&mut self, editor: &Editor, widget: &str, value: Value) -> Result<(), Error> {
        match (widget, value) {
            ("pattern", Value::Text(text)) => self.pattern = text,
            ("replacement", Value::Text(text)) => self.replacement = text,
            ("replace", _) => self.replace(editor)?,
            ("matches", Value::Selected(index)) => {
                let Some(range) = self.found.get(index) else {
                    return Ok(());
                };
                let selection = Selection {
                    anchor: range.start,
                    caret: range.end,
                };
                return editor.set_selections(editor.active()?, vec![selection]);
            }
            (flag, Value::Checked(on)) => {
                if let Some(index) = FLAGS.iter().position(|name| *name == flag) {
                    self.flags[index] = on;
                }
            }
            _ => return Ok(()),
        }
        self.refresh(editor)
    }

    fn replace(&mut self, editor: &Editor) -> Result<(), Error> {
        let regex = build(&self.pattern, self.flags)?;
        let document = editor.active()?;
        let text = editor.text(document)?;
        let edits = regex.captures_iter(&text).filter_map(|captures| {
            let mut with = String::new();
            captures.expand(&self.replacement, &mut with);
            let range = captures.get(0)?.range();
            Some(Edit { range, text: with })
        });
        editor.edit(document, edits.collect())
    }

    fn undecorate(&mut self, editor: &Editor) {
        if let Some(document) = self.decorated.take() {
            let _ = editor.decorate(document, Decorations::default());
        }
    }

    fn refresh(&mut self, editor: &Editor) -> Result<(), Error> {
        let document = editor.active()?;
        if self.decorated != Some(document) {
            self.undecorate(editor);
        }
        let field = |id: &str, value: &str| Widget::Input {
            id: id.into(),
            label: editor.tr(id),
            value: value.into(),
        };
        let mut widgets = vec![field("pattern", &self.pattern)];
        widgets.extend(FLAGS.iter().zip(self.flags).map(|(id, value)| Widget::Checkbox {
            id: (*id).into(),
            label: editor.tr(id),
            value,
        }));
        widgets.push(field("replacement", &self.replacement));
        self.found.clear();
        if !self.pattern.is_empty() {
            match build(&self.pattern, self.flags) {
                Ok(regex) => self.list(editor, document, &regex, &mut widgets)?,
                Err(error) => widgets.push(Widget::Code(error)),
            }
        }
        let spans = self.found.iter().map(|range| (range.clone(), LineTone::Info)).collect();
        let decorations = Decorations {
            spans,
            ..Decorations::default()
        };
        editor.decorate(document, decorations)?;
        self.decorated = Some(document);
        editor.show_panel(PANEL, editor.tr("title"), widgets)
    }

    fn list(
        &mut self,
        editor: &Editor,
        document: DocumentId,
        regex: &Regex,
        widgets: &mut Vec<Widget>,
    ) -> Result<(), Error> {
        let text = editor.text(document)?;
        let matches = search(regex, &text);
        let count = if matches.len() == LIMIT {
            format!("{LIMIT}+")
        } else {
            matches.len().to_string()
        };
        if let Some(captures) = regex.captures(&text) {
            let mut with = String::new();
            captures.expand(&self.replacement, &mut with);
            widgets.push(Widget::Label(editor.tr_with("preview", &[("text", &with)])));
            widgets.push(Widget::Button {
                id: "replace".into(),
                label: editor.tr("replace"),
            });
        }
        widgets.push(Widget::Heading(editor.tr_with("count", &[("count", &count)])));
        let mut columns = vec![editor.tr("line"), editor.tr("match")];
        let names = regex.capture_names().enumerate().skip(1);
        columns.extend(names.map(|(index, name)| {
            let name = name.map_or(index.to_string(), str::to_owned);
            editor.tr_with("group", &[("name", &name)])
        }));
        let rows = matches.iter().take(SHOWN).map(|found| {
            let mut row = vec![(found.line + 1).to_string(), text[found.range.clone()].to_owned()];
            row.extend(found.groups.iter().cloned());
            row
        });
        widgets.push(Widget::Table {
            id: "matches".into(),
            columns,
            rows: rows.collect(),
        });
        self.found = matches.into_iter().map(|found| found.range).collect();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_groups_and_lines() {
        let regex = build(r"(\w)(\d)?", [false; 3]).unwrap();
        let found = search(&regex, "a1\n\nb");
        assert_eq!(found.len(), 2);
        assert_eq!((found[1].line, found[1].range.clone()), (2, 4..5));
        assert_eq!(found[1].groups, ["b", ""]);
    }

    #[test]
    fn empty_matches_and_bad_patterns_are_safe() {
        let regex = build("x*", [false; 3]).unwrap();
        assert_eq!(search(&regex, "é\n").len(), 3);
        assert!(build("(", [false; 3]).is_err());
    }
}
