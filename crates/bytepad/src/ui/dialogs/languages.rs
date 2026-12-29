use super::{footer, labelled, primary, secondary, tabs, text_field, window};
use crate::app::{App, Tone};
use bytepad_i18n::t;
use bytepad_syntax::{
    BlockComment, FoldPair, KeywordGroup, LanguageDef, StringDef, Style, import_udl_xml,
};
use eframe::egui::{self, ComboBox, Id, RichText, ScrollArea, TextEdit, Ui};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Section {
    #[default]
    General,
    Keywords,
    Delimiters,
    Folding,
    Source,
}

#[derive(Default)]
pub struct State {
    draft: Option<Draft>,
    template: String,
}

struct Draft {
    def: LanguageDef,
    section: Section,
    source: String,
    message: Option<(Tone, String)>,
    original: Option<String>,
}

impl Draft {
    fn new(def: LanguageDef, original: Option<String>) -> Self {
        Self {
            def,
            section: Section::General,
            source: String::new(),
            message: None,
            original,
        }
    }
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

fn file_for(app: &App, id: &str) -> PathBuf {
    app.paths.languages().join(format!("{id}.toml"))
}

fn blank() -> LanguageDef {
    LanguageDef {
        name: t!("language.new_name").into(),
        strings: vec![StringDef {
            open: "\"".into(),
            close: "\"".into(),
            escape: "\\".into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

impl App {
    pub fn import_language(&mut self, path: &Path) {
        let parsed = std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|source| {
                if source.trim_start().starts_with('<') {
                    import_udl_xml(&source).map_err(|e| e.to_string())
                } else {
                    LanguageDef::from_toml(&source)
                        .map(|d| vec![d])
                        .map_err(|e| e.to_string())
                }
            });
        let outcome = parsed.and_then(|defs| {
            let count = defs.len();
            for def in defs {
                self.store_language(def, None)?;
            }
            Ok(count)
        });
        match outcome {
            Ok(count) => self.toast(Tone::Success, t!("language.imported", count = count)),
            Err(error) => self.toast(Tone::Error, error),
        }
    }

    fn store_language(
        &mut self,
        mut def: LanguageDef,
        original: Option<&str>,
    ) -> Result<String, String> {
        if def.id.is_empty() {
            def.id = slug(&def.name);
        }
        if def.id.is_empty() || def.id.contains(['/', '\\', '.']) {
            return Err(t!("language.name_needed").into());
        }
        let id = def.id.clone();
        let source = def.to_toml().map_err(|e| e.to_string())?;
        self.registry.add_user(def).map_err(|e| e.to_string())?;
        let target = file_for(self, &id);
        std::fs::create_dir_all(self.paths.languages())
            .and_then(|()| bytepad_core::file::write_atomic(&target, source.as_bytes()))
            .map_err(|e| e.to_string())?;
        if let Some(old) = original.filter(|old| *old != id) {
            self.registry.remove_user(old);
            let _ = std::fs::remove_file(file_for(self, old));
        }
        self.refresh_language(&id);
        Ok(id)
    }

    fn refresh_language(&mut self, id: &str) {
        for open in self.docs.values_mut().filter(|d| d.doc.language == id) {
            open.set_language(id, &self.registry);
        }
    }

    fn delete_language(&mut self, id: &str) {
        self.registry.remove_user(id);
        let _ = std::fs::remove_file(file_for(self, id));
        self.refresh_language(id);
    }
}

pub fn show(app: &mut App, ctx: &egui::Context) -> bool {
    if app.dialogs.languages.draft.is_some() {
        editor(app, ctx)
    } else {
        list(app, ctx)
    }
}

fn list(app: &mut App, ctx: &egui::Context) -> bool {
    window(
        app,
        ctx,
        "languages",
        t!("language.title"),
        520.0,
        |app, ui| {
            let all = app.registry.ids();
            let users: Vec<_> = all.iter().filter(|l| l.user).collect();
            if users.is_empty() {
                super::super::muted(ui, t!("language.none"));
            }
            let mut edit = None;
            ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for info in &users {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&info.name).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(t!("language.delete")).clicked() {
                                app.delete_language(&info.id);
                            }
                            if ui.button(t!("language.edit")).clicked() {
                                edit = app.registry.get(&info.id).map(|l| {
                                    Draft::new(l.definition().clone(), Some(info.id.clone()))
                                });
                            }
                        });
                    });
                }
            });
            ui.add_space(8.0);
            labelled(ui, t!("language.based_on"), |ui| {
                let chosen = &mut app.dialogs.languages.template;
                let current = all
                    .iter()
                    .find(|l| l.id == *chosen)
                    .map_or(t!("language.empty"), |l| l.name.as_str());
                ComboBox::from_id_salt("template")
                    .selected_text(current)
                    .height(320.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(chosen, String::new(), t!("language.empty"));
                        for info in &all {
                            ui.selectable_value(chosen, info.id.clone(), &info.name);
                        }
                    });
            });
            footer(ui, |ui| {
                if primary(ui, app, t!("language.create"), true) {
                    let template = app.registry.get(&app.dialogs.languages.template);
                    let def = template.map_or_else(blank, |language| {
                        let mut def = language.definition().clone();
                        def.name = t!("language.copy_of", name = def.name);
                        def.id = String::new();
                        def.extensions.clear();
                        def.filenames.clear();
                        def.first_line.clear();
                        def
                    });
                    edit = Some(Draft::new(def, None));
                }
                if secondary(ui, crate::command::Action::ImportLanguage.label()) {
                    app.jobs
                        .pick(crate::app::jobs::Purpose::ImportLanguage, None, None);
                }
            });
            if edit.is_some() {
                app.dialogs.languages.draft = edit;
            }
            true
        },
    )
}

fn editor(app: &mut App, ctx: &egui::Context) -> bool {
    let Some(mut draft) = app.dialogs.languages.draft.take() else {
        return true;
    };
    let mut finished = false;
    let keep = window(
        app,
        ctx,
        "language",
        t!("language.editor"),
        640.0,
        |app, ui| {
            let before = draft.section;
            tabs(
                ui,
                app,
                &mut draft.section,
                &[
                    (Section::General, t!("language.general")),
                    (Section::Keywords, t!("language.keywords")),
                    (Section::Delimiters, t!("language.delimiters")),
                    (Section::Folding, t!("language.folding")),
                    (Section::Source, t!("language.source")),
                ],
            );
            if draft.section != before {
                leave(&mut draft, before);
            }
            ScrollArea::vertical()
                .max_height(400.0)
                .auto_shrink([false, true])
                .show(ui, |ui| match draft.section {
                    Section::General => general(ui, &mut draft.def),
                    Section::Keywords => keywords(ui, &mut draft.def),
                    Section::Delimiters => delimiters(ui, &mut draft.def),
                    Section::Folding => folding(ui, &mut draft.def),
                    Section::Source => {
                        ui.add(
                            TextEdit::multiline(&mut draft.source)
                                .code_editor()
                                .desired_rows(20)
                                .desired_width(f32::INFINITY),
                        );
                    }
                });
            if let Some((_, message)) = &draft.message {
                ui.colored_label(app.theme.danger, message);
            }
            footer(ui, |ui| {
                if primary(ui, app, t!("prompt.save"), true) {
                    let section = draft.section;
                    if leave(&mut draft, section) {
                        match app.store_language(draft.def.clone(), draft.original.as_deref()) {
                            Ok(id) => {
                                finished = true;
                                app.toast(Tone::Success, t!("language.saved", name = id));
                            }
                            Err(error) => draft.message = Some((Tone::Error, error)),
                        }
                    }
                }
                if secondary(ui, t!("prompt.cancel")) {
                    finished = true;
                }
            });
            true
        },
    );
    if keep && !finished {
        app.dialogs.languages.draft = Some(draft);
    }
    true
}

fn leave(draft: &mut Draft, from: Section) -> bool {
    draft.message = None;
    if from == Section::Source {
        match LanguageDef::from_toml(&draft.source) {
            Ok(def) => draft.def = def,
            Err(error) => {
                draft.section = Section::Source;
                draft.message = Some((Tone::Error, error.to_string()));
                return false;
            }
        }
    }
    if draft.section == Section::Source {
        draft.source = draft.def.to_toml().unwrap_or_default();
    }
    true
}

fn words(
    ui: &mut Ui,
    list: &mut Vec<String>,
    salt: impl std::hash::Hash + std::fmt::Debug,
    rows: usize,
) {
    let id = ui.make_persistent_id(("words", salt));
    let joined = list.join(" ");
    let mut text = ui
        .data(|d| d.get_temp::<String>(id))
        .filter(|t| t.split_whitespace().eq(list.iter()))
        .unwrap_or(joined);
    let widget = if rows > 1 {
        TextEdit::multiline(&mut text).desired_rows(rows)
    } else {
        TextEdit::singleline(&mut text)
    };
    if ui
        .add(
            widget
                .desired_width(ui.available_width())
                .margin(egui::vec2(8.0, 6.0)),
        )
        .changed()
    {
        *list = text.split_whitespace().map(str::to_owned).collect();
    }
    ui.data_mut(|d| d.insert_temp(id, text));
}

fn general(ui: &mut Ui, def: &mut LanguageDef) {
    labelled(ui, t!("language.name"), |ui| {
        text_field(ui, &mut def.name, false);
    });
    labelled(ui, t!("language.extensions"), |ui| {
        words(ui, &mut def.extensions, "extensions", 1)
    });
    labelled(ui, t!("language.filenames"), |ui| {
        words(ui, &mut def.filenames, "filenames", 1)
    });
    labelled(ui, t!("language.word_chars"), |ui| {
        text_field(ui, &mut def.word_chars, false);
    });
    let mut insensitive = !def.case_sensitive;
    ui.checkbox(&mut insensitive, t!("language.ignore_case"));
    def.case_sensitive = !insensitive;
    ui.checkbox(&mut def.numbers.enabled, t!("language.numbers"));
    ui.checkbox(&mut def.calls, t!("language.calls"));
}

fn style_picker(ui: &mut Ui, id: Id, style: &mut Style) {
    ComboBox::from_id_salt(id)
        .width(170.0)
        .height(320.0)
        .selected_text(super::styles::label(*style))
        .show_ui(ui, |ui| {
            for option in Style::ALL {
                ui.selectable_value(style, *option, super::styles::label(*option));
            }
        });
}

fn keywords(ui: &mut Ui, def: &mut LanguageDef) {
    let mut remove = None;
    for (index, group) in def.keywords.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            style_picker(ui, Id::unique(("group", index)), &mut group.style);
            ui.checkbox(&mut group.prefix, t!("language.prefix"));
            if ui.button(t!("language.delete")).clicked() {
                remove = Some(index);
            }
        });
        words(ui, &mut group.words, ("keywords", index), 3);
        ui.add_space(6.0);
    }
    if let Some(index) = remove {
        def.keywords.remove(index);
    }
    if ui.button(t!("language.add_group")).clicked() {
        def.keywords.push(KeywordGroup::default());
    }
}

fn pair(ui: &mut Ui, open: &mut String, close: &mut String) {
    ui.add(
        TextEdit::singleline(open)
            .desired_width(64.0)
            .hint_text(t!("language.open"))
            .margin(egui::vec2(8.0, 5.0)),
    );
    ui.add(
        TextEdit::singleline(close)
            .desired_width(64.0)
            .hint_text(t!("language.close"))
            .margin(egui::vec2(8.0, 5.0)),
    );
}

fn delimiters(ui: &mut Ui, def: &mut LanguageDef) {
    super::super::heading(ui, t!("language.line_comment"));
    words(ui, &mut def.line_comments, "line_comments", 1);
    super::super::heading(ui, t!("language.block_comment"));
    let mut remove = None;
    for (index, comment) in def.block_comments.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            pair(ui, &mut comment.open, &mut comment.close);
            ui.checkbox(&mut comment.nested, t!("language.nested"));
            if ui.button(t!("language.delete")).clicked() {
                remove = Some(index);
            }
        });
    }
    if let Some(index) = remove.take() {
        def.block_comments.remove(index);
    }
    if ui.button(t!("language.add")).clicked() {
        def.block_comments.push(BlockComment {
            open: "/*".into(),
            close: "*/".into(),
            ..Default::default()
        });
    }
    super::super::heading(ui, t!("language.strings"));
    for (index, string) in def.strings.iter_mut().enumerate() {
        ui.push_id(("string", index), |ui| {
            ui.horizontal(|ui| {
                pair(ui, &mut string.open, &mut string.close);
                ui.add(
                    TextEdit::singleline(&mut string.escape)
                        .desired_width(64.0)
                        .hint_text(t!("language.escape"))
                        .margin(egui::vec2(8.0, 5.0)),
                );
                style_picker(ui, Id::unique(("string_style", index)), &mut string.style);
                ui.checkbox(&mut string.multiline, t!("language.multiline"));
                if ui.button(t!("language.delete")).clicked() {
                    remove = Some(index);
                }
            });
        });
    }
    if let Some(index) = remove {
        def.strings.remove(index);
    }
    ui.push_id("add_string", |ui| {
        if ui.button(t!("language.add")).clicked() {
            def.strings.push(StringDef {
                open: "'".into(),
                close: "'".into(),
                ..Default::default()
            });
        }
    });
    super::super::heading(ui, t!("language.operators"));
    words(ui, &mut def.operators, "operators", 2);
}

fn folding(ui: &mut Ui, def: &mut LanguageDef) {
    ui.checkbox(&mut def.fold.indentation, t!("language.fold_indentation"));
    ui.checkbox(&mut def.fold.comments, t!("language.fold_comments"));
    let mut remove = None;
    for (index, fold) in def.fold.pairs.iter_mut().enumerate() {
        ui.push_id(("fold", index), |ui| {
            ui.horizontal(|ui| {
                for (list, hint) in [
                    (&mut fold.open, t!("language.open")),
                    (&mut fold.middle, t!("language.middle")),
                    (&mut fold.close, t!("language.close")),
                ] {
                    ui.allocate_ui(egui::vec2(140.0, 30.0), |ui| {
                        words(ui, list, ("fold", index, hint), 1)
                    })
                    .response
                    .on_hover_text(hint);
                }
                if ui.button(t!("language.delete")).clicked() {
                    remove = Some(index);
                }
            });
        });
    }
    if let Some(index) = remove {
        def.fold.pairs.remove(index);
    }
    if ui.button(t!("language.add")).clicked() {
        def.fold.pairs.push(FoldPair::default());
    }
}
