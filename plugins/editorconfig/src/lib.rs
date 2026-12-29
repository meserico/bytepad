mod glob;
mod rules;
#[allow(dead_code)]
use bytepad_plugin::helpers as shared;

use bytepad_plugin::{DocumentId, Edit, Editor, Error, Event, Indent, Plugin, Tone, Widget, register};
use rules::{Rule, folders, parse, resolve};
use shared::fits;

const PANEL: &str = "rules";
const COST: usize = 600;

#[derive(Default)]
struct EditorConfig {
    visible: bool,
}

register!(EditorConfig);

struct Found {
    files: Vec<String>,
    rules: Vec<Rule>,
}

impl Plugin for EditorConfig {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error> {
        match event {
            Event::Command { id } => match id.as_str() {
                "apply" => {
                    let document = editor.active()?;
                    let rules = find(editor, document)?.ok_or_else(|| editor.error("save_first"))?.rules;
                    if rules.is_empty() {
                        return editor.notify(editor.tr("no_rules"), Tone::Info);
                    }
                    set_indent(editor, document, &rules)?;
                    format(editor, document, &rules)?;
                    editor.notify(editor.tr("applied"), Tone::Success)
                }
                "sample" => {
                    let info = editor.info(editor.active()?)?;
                    let Indent { width, use_spaces } = info.indent;
                    let text = rules::sample(width, use_spaces, &info.encoding, &info.line_ending);
                    editor.new_document(text, "editorconfig").map(|_| ())
                }
                _ if self.visible => {
                    self.visible = false;
                    editor.hide_panel(PANEL)
                }
                _ => {
                    self.visible = true;
                    show(editor, editor.active()?)
                }
            },
            Event::Startup { .. } => update_all(editor),
            Event::DocumentOpened { document } => update(editor, document),
            Event::DocumentActivated { document } => {
                update(editor, document)?;
                if self.visible { show(editor, document) } else { Ok(()) }
            }
            Event::BeforeSave { document, path } if !editor.info(document)?.read_only => match search(editor, &path) {
                Some(found) => format(editor, document, &found.rules),
                None => Ok(()),
            },
            Event::DocumentSaved { document } => {
                let path = editor.info(document)?.path.unwrap_or_default();
                if path.ends_with(rules::NAME) {
                    update_all(editor)?;
                } else {
                    update(editor, document)?;
                }
                if self.visible {
                    show(editor, editor.active()?)
                } else {
                    Ok(())
                }
            }
            _ => Ok(()),
        }
    }
}

fn find(editor: &Editor, document: DocumentId) -> Result<Option<Found>, Error> {
    Ok(editor.info(document)?.path.and_then(|path| search(editor, &path)))
}

fn search(editor: &Editor, path: &str) -> Option<Found> {
    let mut files = Vec::new();
    let mut configs = Vec::new();
    for folder in folders(path) {
        let Ok(text) = editor.read_file(&folder.file) else {
            continue;
        };
        let config = parse(&text);
        let root = config.root;
        files.push(folder.file);
        configs.push((config, folder.relative));
        if root {
            break;
        }
    }
    Some(Found {
        files,
        rules: resolve(&configs),
    })
}

fn update_all(editor: &Editor) -> Result<(), Error> {
    for document in editor.documents()? {
        update(editor, document.id)?;
    }
    Ok(())
}

fn update(editor: &Editor, document: DocumentId) -> Result<(), Error> {
    match find(editor, document)? {
        Some(found) => set_indent(editor, document, &found.rules),
        None => Ok(()),
    }
}

fn set_indent(editor: &Editor, document: DocumentId, rules: &[Rule]) -> Result<(), Error> {
    let current = editor.info(document)?.indent;
    match rules::indent(rules, (current.width, current.use_spaces)) {
        Some((width, use_spaces)) if (width, use_spaces) != (current.width, current.use_spaces) => {
            editor.set_indent(document, Indent { width, use_spaces })
        }
        _ => Ok(()),
    }
}

fn format(editor: &Editor, document: DocumentId, rules: &[Rule]) -> Result<(), Error> {
    if rules.is_empty() {
        return Ok(());
    }
    let info = editor.info(document)?;
    let small = fits(info.length, COST);
    let cleaning = rules::needs_cleaning(rules);
    if small && cleaning {
        let edits = rules::clean(rules, &editor.text(document)?);
        if !edits.is_empty() {
            let edits = edits.into_iter().map(|(range, text)| Edit { range, text });
            editor.edit(document, edits.collect())?;
        }
    }
    let latin = rules.iter().any(|rule| rule.value == "latin1");
    let encoding = match latin {
        true if small => rules::encoding(rules, &info.encoding, &editor.text(document)?),
        true => None,
        false => rules::encoding(rules, &info.encoding, ""),
    };
    let ending = rules::line_ending(rules).filter(|name| *name != info.line_ending);
    if encoding.is_some() || ending.is_some() {
        editor.set_format(document, encoding.map(str::to_owned), ending.map(str::to_owned))?;
    }
    if !small && (cleaning || latin) {
        return Err(editor.error("too_large"));
    }
    Ok(())
}

fn show(editor: &Editor, document: DocumentId) -> Result<(), Error> {
    let title = editor.tr("name");
    let Some(found) = find(editor, document)? else {
        return editor.show_panel(PANEL, title, vec![Widget::Label(editor.tr("save_first"))]);
    };
    let mut widgets = Vec::new();
    if found.rules.is_empty() {
        widgets.push(Widget::Label(editor.tr("no_rules")));
    } else {
        widgets.push(Widget::Heading(editor.tr("rules")));
        let row = |rule: &Rule| {
            vec![
                rule.key.clone(),
                rule.value.clone(),
                format!("[{}]", rule.section),
                (rule.file + 1).to_string(),
            ]
        };
        widgets.push(Widget::Table {
            id: "rules".into(),
            columns: vec![
                editor.tr("property"),
                editor.tr("value"),
                editor.tr("section"),
                editor.tr("file"),
            ],
            rows: found.rules.iter().take(5000).map(row).collect(),
        });
    }
    if !found.files.is_empty() {
        widgets.push(Widget::Heading(editor.tr("files")));
        let files = found.files.iter().enumerate();
        widgets.extend(files.map(|(index, file)| Widget::Label(format!("{}.\u{a0}{file}", index + 1))));
    }
    editor.show_panel(PANEL, title, widgets)
}
