use crate::{
    Decorations, DocumentId, DocumentInfo, Edit, Error, Indent, Request, Response, Selection, Time, Tone, Widget,
    wire::call,
};
use std::ops::Range;

pub struct Editor(());

fn unexpected(response: Response) -> Error {
    match response {
        Response::Failed(message) => Error(message),
        other => Error(format!("unexpected reply: {other:?}")),
    }
}

macro_rules! reply {
    ($request:expr, $pattern:pat => $value:expr) => {
        match call(&$request) {
            $pattern => Ok($value),
            other => Err(unexpected(other)),
        }
    };
}

fn done(request: Request) -> Result<(), Error> {
    reply!(request, Response::Done => ())
}

impl Editor {
    pub(crate) fn new() -> Self {
        Self(())
    }

    pub fn active(&self) -> Result<DocumentId, Error> {
        reply!(Request::Active, Response::Document(Some(id)) => id)
    }

    pub fn documents(&self) -> Result<Vec<DocumentInfo>, Error> {
        reply!(Request::Documents, Response::Documents(list) => list)
    }

    pub fn info(&self, document: DocumentId) -> Result<DocumentInfo, Error> {
        reply!(Request::Info(document), Response::Info(info) => info)
    }

    pub fn activate(&self, document: DocumentId) -> Result<(), Error> {
        done(Request::Activate(document))
    }

    pub fn new_document(&self, text: impl Into<String>, language: impl Into<String>) -> Result<DocumentId, Error> {
        let (text, language) = (text.into(), language.into());
        reply!(Request::NewDocument { text, language }, Response::Document(Some(id)) => id)
    }

    pub fn set_language(&self, document: DocumentId, language: impl Into<String>) -> Result<(), Error> {
        let language = language.into();
        done(Request::SetLanguage { document, language })
    }

    pub fn text(&self, document: DocumentId) -> Result<String, Error> {
        reply!(Request::Text { document, range: None }, Response::Text(Some(text)) => text)
    }

    pub fn slice(&self, document: DocumentId, range: Range<usize>) -> Result<String, Error> {
        reply!(Request::Text { document, range: Some(range) }, Response::Text(Some(text)) => text)
    }

    pub fn lines(&self, document: DocumentId, range: Range<usize>) -> Result<Vec<String>, Error> {
        reply!(Request::Lines { document, range }, Response::Names(lines) => lines)
    }

    pub fn line_at(&self, document: DocumentId, position: usize) -> Result<usize, Error> {
        reply!(Request::LineAt { document, position }, Response::Number(line) => line)
    }

    pub fn line_start(&self, document: DocumentId, line: usize) -> Result<usize, Error> {
        reply!(Request::LineStart { document, line }, Response::Number(position) => position)
    }

    pub fn edit(&self, document: DocumentId, edits: Vec<Edit>) -> Result<(), Error> {
        done(Request::Edit { document, edits })
    }

    pub fn replace(&self, document: DocumentId, range: Range<usize>, text: impl Into<String>) -> Result<(), Error> {
        let text = text.into();
        self.edit(document, vec![Edit { range, text }])
    }

    pub fn selections(&self, document: DocumentId) -> Result<Vec<Selection>, Error> {
        reply!(Request::Selections(document), Response::Selections(list) => list)
    }

    pub fn set_selections(&self, document: DocumentId, selections: Vec<Selection>) -> Result<(), Error> {
        done(Request::SetSelections { document, selections })
    }

    pub fn replace_selections(&self, document: DocumentId, change: impl Fn(&str) -> String) -> Result<(), Error> {
        let mut edits = Vec::new();
        for selection in self.selections(document)? {
            let range = selection.range();
            let text = change(&self.slice(document, range.clone())?);
            edits.push(Edit { range, text });
        }
        self.edit(document, edits)
    }

    pub fn mark(&self, document: DocumentId, style: u8, ranges: Vec<Range<usize>>) -> Result<(), Error> {
        done(Request::Mark {
            document,
            style,
            ranges,
        })
    }

    pub fn clear_marks(&self, document: DocumentId, style: u8) -> Result<(), Error> {
        done(Request::ClearMarks { document, style })
    }

    pub fn bookmarks(&self, document: DocumentId) -> Result<Vec<usize>, Error> {
        reply!(Request::Bookmarks(document), Response::Numbers(lines) => lines)
    }

    pub fn set_bookmarks(&self, document: DocumentId, lines: Vec<usize>) -> Result<(), Error> {
        done(Request::SetBookmarks { document, lines })
    }

    pub fn notify(&self, text: impl Into<String>, tone: Tone) -> Result<(), Error> {
        let text = text.into();
        done(Request::Notify { text, tone })
    }

    pub fn set_status(&self, text: impl Into<String>) -> Result<(), Error> {
        done(Request::SetStatus(text.into()))
    }

    pub fn show_panel(
        &self,
        panel: impl Into<String>,
        title: impl Into<String>,
        widgets: Vec<Widget>,
    ) -> Result<(), Error> {
        let (panel, title) = (panel.into(), title.into());
        done(Request::ShowPanel { panel, title, widgets })
    }

    pub fn hide_panel(&self, panel: impl Into<String>) -> Result<(), Error> {
        done(Request::HidePanel(panel.into()))
    }

    pub fn run_action(&self, action: impl Into<String>) -> Result<(), Error> {
        done(Request::RunAction(action.into()))
    }

    pub fn load_data(&self, key: impl Into<String>) -> Result<Option<String>, Error> {
        reply!(Request::LoadData(key.into()), Response::Text(value) => value)
    }

    pub fn store_data(&self, key: impl Into<String>, value: Option<String>) -> Result<(), Error> {
        let key = key.into();
        done(Request::StoreData { key, value })
    }

    pub fn read_clipboard(&self) -> Result<Option<String>, Error> {
        reply!(Request::ReadClipboard, Response::Text(text) => text)
    }

    pub fn write_clipboard(&self, text: impl Into<String>) -> Result<(), Error> {
        done(Request::WriteClipboard(text.into()))
    }

    pub fn read_file(&self, path: impl Into<String>) -> Result<String, Error> {
        reply!(Request::ReadFile(path.into()), Response::Text(Some(text)) => text)
    }

    pub fn write_file(&self, path: impl Into<String>, text: impl Into<String>) -> Result<(), Error> {
        let (path, text) = (path.into(), text.into());
        done(Request::WriteFile { path, text })
    }

    pub fn list_folder(&self, path: impl Into<String>) -> Result<Vec<String>, Error> {
        reply!(Request::ListFolder(path.into()), Response::Names(names) => names)
    }

    pub fn open_file(&self, path: impl Into<String>) -> Result<DocumentId, Error> {
        reply!(Request::OpenFile(path.into()), Response::Document(Some(id)) => id)
    }

    pub fn transform(&self, change: impl Fn(&str) -> Result<String, Error>) -> Result<(), Error> {
        let document = self.active()?;
        let mut ranges: Vec<_> = self.selections(document)?.iter().map(Selection::range).collect();
        ranges.retain(|range| !range.is_empty());
        if ranges.is_empty() {
            ranges.push(0..self.info(document)?.length);
        }
        let mut edits = Vec::new();
        for range in ranges {
            let before = self.slice(document, range.clone())?;
            let text = change(&before)?;
            if text != before {
                edits.push(Edit { range, text });
            }
        }
        if edits.is_empty() {
            Ok(())
        } else {
            self.edit(document, edits)
        }
    }

    pub fn insert(&self, text: impl Into<String>) -> Result<(), Error> {
        let text = text.into();
        self.replace_selections(self.active()?, |_| text.clone())
    }

    pub fn tr(&self, key: &str) -> String {
        match call(&Request::Translate(key.to_owned())) {
            Response::Text(Some(text)) => text,
            _ => key.to_owned(),
        }
    }

    pub fn tr_with(&self, key: &str, arguments: &[(&str, &dyn std::fmt::Display)]) -> String {
        arguments.iter().fold(self.tr(key), |text, (name, value)| {
            text.replace(&format!("{{{name}}}"), &value.to_string())
        })
    }

    pub fn error(&self, key: &str) -> Error {
        Error(self.tr(key))
    }

    pub fn show_dialog(
        &self,
        dialog: impl Into<String>,
        title: impl Into<String>,
        confirm: impl Into<String>,
        widgets: Vec<Widget>,
    ) -> Result<(), Error> {
        let (dialog, title, confirm) = (dialog.into(), title.into(), confirm.into());
        done(Request::ShowDialog {
            dialog,
            title,
            confirm,
            widgets,
        })
    }

    pub fn decorate(&self, document: DocumentId, decorations: Decorations) -> Result<(), Error> {
        done(Request::Decorate { document, decorations })
    }

    pub fn side_by_side(&self, left: DocumentId, right: DocumentId) -> Result<(), Error> {
        done(Request::SideBySide { left, right })
    }

    pub fn set_indent(&self, document: DocumentId, indent: Indent) -> Result<(), Error> {
        done(Request::SetIndent { document, indent })
    }

    pub fn set_format(
        &self,
        document: DocumentId,
        encoding: Option<String>,
        line_ending: Option<String>,
    ) -> Result<(), Error> {
        done(Request::SetFormat {
            document,
            encoding,
            line_ending,
        })
    }

    pub fn consume(&self) -> Result<(), Error> {
        done(Request::Consume)
    }

    pub fn random(&self, count: usize) -> Result<Vec<u8>, Error> {
        reply!(Request::Random(count), Response::Bytes(bytes) => bytes)
    }

    pub fn now(&self) -> Result<Time, Error> {
        reply!(Request::Now, Response::Time(time) => time)
    }
}

pub fn text_value<'a>(values: &'a [(String, crate::Value)], id: &str) -> &'a str {
    values
        .iter()
        .find(|(name, _)| name == id)
        .map_or("", |(_, value)| match value {
            crate::Value::Text(text) => text.as_str(),
            _ => "",
        })
}

pub fn checked_value(values: &[(String, crate::Value)], id: &str) -> bool {
    values
        .iter()
        .any(|(name, value)| name == id && *value == crate::Value::Checked(true))
}

pub fn selected_value(values: &[(String, crate::Value)], id: &str) -> usize {
    values
        .iter()
        .find(|(name, _)| name == id)
        .map_or(0, |(_, value)| match value {
            crate::Value::Selected(index) => *index,
            _ => 0,
        })
}
