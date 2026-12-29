use super::{super::fonts, labelled, tabs, text_field, window};
use crate::{
    app::App,
    command::Command,
    settings::{CaretStyle, Completion, FileWatch, Settings},
};
use bytepad_core::{edit::Indent, encoding, text::Eol};
use bytepad_i18n::t;
use eframe::egui::{self, ComboBox, DragValue, ScrollArea, Slider, Ui};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    General,
    Editor,
    Margins,
    Indentation,
    Completion,
    Files,
    Search,
}

#[derive(Default)]
pub struct State {
    page: Page,
    fonts: Option<Vec<String>>,
}

fn combo<T: PartialEq + Clone>(ui: &mut Ui, id: &str, value: &mut T, options: &[(T, &str)]) {
    let current = options.iter().find(|o| o.0 == *value).map_or("", |o| o.1);
    ComboBox::from_id_salt(id)
        .width(220.0)
        .height(360.0)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (option, label) in options {
                ui.selectable_value(value, option.clone(), *label);
            }
        });
}

pub fn show(app: &mut App, ctx: &egui::Context) -> bool {
    let before = app.settings.clone();
    let keep = window(
        app,
        ctx,
        "preferences",
        t!("pref.title"),
        680.0,
        |app, ui| {
            let mut page = app.dialogs.preferences.page;
            tabs(
                ui,
                app,
                &mut page,
                &[
                    (Page::General, t!("pref.general")),
                    (Page::Editor, t!("pref.editor")),
                    (Page::Margins, t!("pref.margins")),
                    (Page::Indentation, t!("pref.indentation")),
                    (Page::Completion, t!("pref.completion")),
                    (Page::Files, t!("pref.files")),
                    (Page::Search, t!("pref.search")),
                ],
            );
            app.dialogs.preferences.page = page;
            ScrollArea::vertical()
                .max_height(440.0)
                .auto_shrink([false, true])
                .show(ui, |ui| match page {
                    Page::General => general(app, ui, ctx),
                    Page::Editor => editor(app, ui),
                    Page::Margins => margins(&mut app.settings, ui),
                    Page::Indentation => indentation(app, ui),
                    Page::Completion => completion(&mut app.settings, ui),
                    Page::Files => files(app, ui),
                    Page::Search => search(&mut app.settings, ui),
                });
            true
        },
    );
    if before.font != app.settings.font {
        fonts::install(ctx, app.settings.font.as_deref());
    }
    if before.ui_scale != app.settings.ui_scale && !ctx.input(|i| i.pointer.any_down()) {
        app.apply_appearance(ctx);
    }
    if !keep {
        app.dialogs.preferences.fonts = None;
        app.apply_appearance(ctx);
    }
    keep
}

fn general(app: &mut App, ui: &mut Ui, ctx: &egui::Context) {
    labelled(ui, t!("menu.locale"), |ui| {
        let current = bytepad_i18n::current();
        ComboBox::from_id_salt("locale")
            .width(220.0)
            .height(360.0)
            .selected_text(current.name)
            .show_ui(ui, |ui| {
                for locale in bytepad_i18n::LOCALES {
                    if ui
                        .selectable_label(locale.code == current.code, locale.name)
                        .clicked()
                    {
                        app.run(ctx, Command::SetLocale(locale.code.into()));
                    }
                }
            });
    });
    labelled(ui, t!("menu.theme"), |ui| {
        let current = super::super::theme::list()
            .find(|t| t.0 == app.settings.theme)
            .map_or("", |t| t.1);
        ComboBox::from_id_salt("theme")
            .width(220.0)
            .selected_text(current)
            .show_ui(ui, |ui| {
                for (id, name, _) in super::super::theme::list() {
                    if ui
                        .selectable_label(app.settings.theme == id, name)
                        .clicked()
                    {
                        app.run(ctx, Command::SetTheme(id.into()));
                    }
                }
            });
    });
    let s = &mut app.settings;
    labelled(ui, t!("pref.scale"), |ui| {
        ui.add(Slider::new(&mut s.ui_scale, 0.7..=2.0).step_by(0.05));
    });
    ui.checkbox(&mut s.show_toolbar, t!("pref.toolbar"));
    ui.checkbox(&mut s.show_status_bar, t!("pref.status_bar"));
    ui.checkbox(&mut s.restore_session, t!("pref.restore_session"));
    ui.add_enabled(
        s.restore_session,
        egui::Checkbox::new(&mut s.snapshot, t!("pref.snapshot")),
    );
    labelled(ui, t!("pref.snapshot_seconds"), |ui| {
        ui.add_enabled(
            s.restore_session && s.snapshot,
            DragValue::new(&mut s.snapshot_seconds).range(1..=600),
        );
    });
    ui.checkbox(&mut s.single_window, t!("pref.single_window"));
    ui.checkbox(&mut s.confirm_save_all, t!("pref.confirm_save_all"));
    ui.checkbox(&mut s.confirm_replace_all, t!("pref.confirm_replace_all"));
}

fn editor(app: &mut App, ui: &mut Ui) {
    labelled(ui, t!("pref.font"), |ui| {
        let list = app
            .dialogs
            .preferences
            .fonts
            .get_or_insert_with(fonts::families);
        let current = app
            .settings
            .font
            .clone()
            .unwrap_or_else(|| "JetBrains Mono".into());
        ComboBox::from_id_salt("font")
            .width(260.0)
            .height(360.0)
            .selected_text(current)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut app.settings.font, None, "JetBrains Mono");
                for family in list.iter() {
                    ui.selectable_value(&mut app.settings.font, Some(family.clone()), family);
                }
            });
    });
    let s = &mut app.settings;
    labelled(ui, t!("pref.font_size"), |ui| {
        ui.add(Slider::new(&mut s.font_size, 7.0..=40.0).step_by(0.5));
    });
    labelled(ui, t!("pref.line_height"), |ui| {
        ui.add(Slider::new(&mut s.line_height, 1.0..=2.5).step_by(0.05));
    });
    labelled(ui, t!("pref.caret"), |ui| {
        combo(
            ui,
            "caret",
            &mut s.caret,
            &[
                (CaretStyle::Line, t!("pref.caret_line")),
                (CaretStyle::Block, t!("pref.caret_block")),
                (CaretStyle::Underline, t!("pref.caret_underline")),
            ],
        );
    });
    labelled(ui, t!("pref.caret_width"), |ui| {
        ui.add(Slider::new(&mut s.caret_width, 1.0..=5.0).step_by(0.5));
    });
    ui.checkbox(&mut s.caret_blink, t!("pref.caret_blink"));
    ui.checkbox(&mut s.word_wrap, t!("cmd.word_wrap"));
    ui.checkbox(&mut s.highlight_current_line, t!("pref.current_line"));
    ui.checkbox(&mut s.scroll_past_end, t!("pref.scroll_past_end"));
    ui.checkbox(&mut s.clickable_links, t!("pref.links"));
    ui.checkbox(&mut s.highlight_occurrences, t!("pref.occurrences"));
    ui.indent("occurrences", |ui| {
        ui.add_enabled(
            s.highlight_occurrences,
            egui::Checkbox::new(&mut s.occurrences_match_case, t!("find.match_case")),
        );
        ui.add_enabled(
            s.highlight_occurrences,
            egui::Checkbox::new(&mut s.occurrences_whole_word, t!("find.whole_word")),
        );
    });
    labelled(ui, t!("language.word_chars"), |ui| {
        text_field(ui, &mut s.word_chars, false);
    });
}

fn margins(s: &mut Settings, ui: &mut Ui) {
    ui.checkbox(&mut s.show_line_numbers, t!("pref.line_numbers"));
    ui.checkbox(&mut s.show_bookmarks, t!("pref.bookmark_margin"));
    ui.checkbox(&mut s.show_folding, t!("pref.fold_margin"));
    ui.checkbox(&mut s.show_changes, t!("pref.change_margin"));
    ui.checkbox(&mut s.show_guides, t!("cmd.show_indent_guides"));
    ui.checkbox(&mut s.show_spaces, t!("cmd.show_spaces"));
    ui.checkbox(&mut s.show_eol, t!("cmd.show_eol"));
    ui.checkbox(&mut s.show_control, t!("cmd.show_control"));
    ui.checkbox(&mut s.show_wrap_symbol, t!("cmd.show_wrap_symbol"));
    labelled(ui, t!("pref.edge"), |ui| {
        ui.add(DragValue::new(&mut s.edge_column).range(0..=1000));
    });
}

fn indent_fields(ui: &mut Ui, indent: &mut Indent) {
    labelled(ui, t!("pref.tab_width"), |ui| {
        ui.add(DragValue::new(&mut indent.width).range(1..=32));
    });
    ui.checkbox(&mut indent.use_spaces, t!("pref.use_spaces"));
}

fn indentation(app: &mut App, ui: &mut Ui) {
    let language = app.current().and_then(|d| {
        d.language()
            .map(|l| (l.id().to_owned(), l.name().to_owned()))
    });
    let s = &mut app.settings;
    indent_fields(ui, &mut s.indent);
    ui.checkbox(&mut s.auto_indent, t!("pref.auto_indent"));
    if let Some((id, name)) = language {
        ui.add_space(10.0);
        let mut custom = s.indent_overrides.contains_key(&id);
        if ui
            .checkbox(&mut custom, t!("pref.indent_for", name = name))
            .changed()
        {
            if custom {
                s.indent_overrides.insert(id.clone(), s.indent);
            } else {
                s.indent_overrides.remove(&id);
            }
        }
        if let Some(indent) = s.indent_overrides.get_mut(&id) {
            ui.push_id("override", |ui| {
                ui.indent("override", |ui| indent_fields(ui, indent))
            });
        }
    }
}

fn completion(s: &mut Settings, ui: &mut Ui) {
    labelled(ui, t!("pref.completion_source"), |ui| {
        combo(
            ui,
            "completion",
            &mut s.completion,
            &[
                (Completion::Off, t!("pref.completion_off")),
                (Completion::Functions, t!("pref.completion_functions")),
                (Completion::Words, t!("pref.completion_words")),
                (Completion::Both, t!("pref.completion_both")),
            ],
        );
    });
    labelled(ui, t!("pref.completion_from"), |ui| {
        ui.add(DragValue::new(&mut s.completion_min_chars).range(1..=9));
    });
    ui.checkbox(
        &mut s.completion_ignore_numbers,
        t!("pref.completion_numbers"),
    );
    ui.checkbox(&mut s.parameter_hints, t!("pref.parameter_hints"));
    ui.checkbox(&mut s.auto_close, t!("pref.auto_close"));
}

fn files(app: &mut App, ui: &mut Ui) {
    let languages: Vec<(String, String)> =
        std::iter::once((String::new(), t!("plain_text").to_owned()))
            .chain(app.registry.ids().into_iter().map(|l| (l.id, l.name)))
            .collect();
    let s = &mut app.settings;
    super::super::heading(ui, t!("pref.new_document"));
    labelled(ui, t!("menu.eol"), |ui| {
        combo(
            ui,
            "eol",
            &mut s.new_eol,
            &[
                (Eol::Crlf, t!("cmd.eol_crlf")),
                (Eol::Lf, t!("cmd.eol_lf")),
                (Eol::Cr, t!("cmd.eol_cr")),
            ],
        );
    });
    labelled(ui, t!("menu.encoding"), |ui| {
        let options: Vec<(String, &str)> = encoding::ALL
            .iter()
            .map(|e| (e.id.to_owned(), e.label))
            .collect();
        combo(ui, "encoding", &mut s.new_encoding, &options);
    });
    labelled(ui, t!("menu.language"), |ui| {
        let options: Vec<(String, &str)> = languages
            .iter()
            .map(|(id, name)| (id.clone(), name.as_str()))
            .collect();
        combo(ui, "language", &mut s.new_language, &options);
    });
    ui.add_space(8.0);
    super::super::heading(ui, t!("pref.files"));
    ui.checkbox(&mut s.detect_encoding, t!("pref.detect_encoding"));
    ui.checkbox(&mut s.backup, t!("pref.backup"));
    labelled(ui, t!("pref.watch"), |ui| {
        combo(
            ui,
            "watch",
            &mut s.watch,
            &[
                (FileWatch::Off, t!("pref.watch_off")),
                (FileWatch::Ask, t!("pref.watch_ask")),
                (FileWatch::Reload, t!("pref.watch_reload")),
            ],
        );
    });
    labelled(ui, t!("pref.recent"), |ui| {
        ui.add(DragValue::new(&mut s.recent_limit).range(0..=50));
    });
    labelled(ui, t!("pref.large_file"), |ui| {
        ui.add(DragValue::new(&mut s.large_file_mb).range(1..=4096));
    });
    labelled(ui, t!("pref.date_format"), |ui| {
        text_field(ui, &mut s.date_format, false);
    });
}

fn search(s: &mut Settings, ui: &mut Ui) {
    labelled(ui, t!("pref.search_url"), |ui| {
        text_field(ui, &mut s.search_url, false);
    });
    super::super::muted(ui, t!("pref.search_url_hint"));
}
