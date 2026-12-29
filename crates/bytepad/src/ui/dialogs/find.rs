use super::{
    super::icons::{Icon, IconButton},
    FindTab, labelled, primary, tabs, window,
};
use crate::app::{App, Tone, jobs::Purpose};
use bytepad_core::search::SearchMode;
use bytepad_i18n::t;
use eframe::egui::{
    self, Align2, Button, CornerRadius, Frame, Key, Margin, Stroke, TextEdit, Ui, vec2,
};

fn history_field(
    ui: &mut Ui,
    id: &str,
    text: &mut String,
    history: &[String],
    focus: bool,
) -> egui::Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let width = ui.available_width() - 30.0;
        let output = TextEdit::singleline(text)
            .id_salt(id)
            .desired_width(width)
            .margin(vec2(8.0, 6.0))
            .show(ui);
        let response = output.response.response;
        if focus {
            response.request_focus();
            let mut state = output.state;
            let end = egui::text::CCursor::new(text.chars().count());
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::default(),
                    end,
                )));
            state.store(ui.ctx(), response.id);
        }
        let button = IconButton::new(Icon::ChevronDown, t!("find.history"))
            .size(28.0)
            .enabled(!history.is_empty())
            .show(ui);
        egui::Popup::menu(&button).show(|ui| {
            super::super::menu::prepare(ui);
            for entry in history {
                let short: String = entry.chars().take(60).collect();
                if super::super::menu::item(ui, &short, "", false, true) {
                    *text = entry.clone();
                }
            }
        });
        response
    })
    .inner
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    incremental(app, ctx);
    let Some(mut tab) = app.dialogs.find else {
        return;
    };
    let focus = std::mem::take(&mut app.find.focus) && !app.find.incremental;
    let keep = window(app, ctx, "find", t!("find.title"), 580.0, |app, ui| {
        let options = [
            (FindTab::Find, t!("find.tab_find")),
            (FindTab::Replace, t!("find.tab_replace")),
            (FindTab::Files, t!("find.tab_files")),
            (FindTab::Mark, t!("find.tab_mark")),
        ];
        tabs(ui, app, &mut tab, &options);
        app.dialogs.find = Some(tab);
        fields(app, ui, tab, focus);
        options_row(app, ui, tab);
        ui.add_space(8.0);
        buttons(app, ui, tab);
        if let Some((tone, message)) = &app.find.message {
            ui.add_space(6.0);
            let color = if *tone == Tone::Error {
                app.theme.danger
            } else {
                app.theme.muted
            };
            ui.colored_label(color, message);
        }
        app.dialogs.find.is_some()
    });
    if !keep && !app.dialogs.confirm_file_replace && !app.dialogs.confirm_open_replace {
        app.dialogs.find = None;
    }
}

fn fields(app: &mut App, ui: &mut Ui, tab: FindTab, focus: bool) {
    let history = app.find.history.clone();
    let mut submitted = false;
    labelled(ui, t!("find.what"), |ui| {
        let response = history_field(ui, "what", &mut app.find.query.pattern, &history, focus);
        submitted = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if submitted {
            response.request_focus();
        }
    });
    if submitted {
        match tab {
            FindTab::Find | FindTab::Replace => {
                let shift = ui.input(|i| i.modifiers.shift);
                app.find_step(app.find.backward == shift);
            }
            FindTab::Files => app.find_in_files(false),
            FindTab::Mark => app.mark_all(),
        }
    }
    if matches!(tab, FindTab::Replace | FindTab::Files) {
        let history = app.find.replace_history.clone();
        labelled(ui, t!("find.with"), |ui| {
            history_field(ui, "with", &mut app.find.replacement, &history, false);
        });
    }
    if tab == FindTab::Files {
        labelled(ui, t!("find.filters"), |ui| {
            ui.add(
                TextEdit::singleline(&mut app.find.filters)
                    .hint_text("*.rs *.toml !target")
                    .desired_width(f32::INFINITY)
                    .margin(vec2(8.0, 6.0)),
            );
        });
        labelled(ui, t!("find.folder"), |ui| {
            ui.horizontal(|ui| {
                let width = ui.available_width() - 34.0;
                ui.add(
                    TextEdit::singleline(&mut app.find.directory)
                        .desired_width(width)
                        .margin(vec2(8.0, 6.0)),
                );
                if IconButton::new(Icon::Folder, t!("find.browse"))
                    .show(ui)
                    .clicked()
                {
                    app.jobs.pick(
                        Purpose::SearchFolder,
                        Some(app.find.directory.clone().into()),
                        None,
                    );
                }
            });
        });
    }
}

fn options_row(app: &mut App, ui: &mut Ui, tab: FindTab) {
    ui.add_space(4.0);
    let find = &mut app.find;
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut find.query.match_case, t!("find.match_case"));
        ui.checkbox(&mut find.query.whole_word, t!("find.whole_word"));
        match tab {
            FindTab::Find | FindTab::Replace => {
                ui.checkbox(&mut find.wrap, t!("find.wrap"));
                ui.checkbox(&mut find.backward, t!("find.backward"));
            }
            FindTab::Files => {
                ui.checkbox(&mut find.recursive, t!("find.recursive"));
                ui.checkbox(&mut find.hidden, t!("find.hidden"));
            }
            FindTab::Mark => {
                ui.checkbox(&mut find.bookmark, t!("find.bookmark"));
                ui.checkbox(&mut find.purge, t!("find.purge"));
            }
        }
        if tab != FindTab::Files
            && ui
                .checkbox(&mut find.in_selection, t!("find.in_selection"))
                .clicked()
        {
            find.scope = None;
        }
    });
    if app.find.in_selection && app.find.scope.is_none() {
        app.find.scope = app
            .current()
            .map(|d| d.doc.selections(app.focused).primary().range());
    }
    let find = &mut app.find;
    ui.horizontal_wrapped(|ui| {
        ui.radio_value(
            &mut find.query.mode,
            SearchMode::Normal,
            t!("find.mode_normal"),
        );
        ui.radio_value(
            &mut find.query.mode,
            SearchMode::Extended,
            t!("find.mode_extended"),
        );
        ui.radio_value(
            &mut find.query.mode,
            SearchMode::Regex,
            t!("find.mode_regex"),
        );
        ui.add_enabled(
            find.query.mode == SearchMode::Regex,
            egui::Checkbox::new(&mut find.query.dot_matches_newline, t!("find.dot_newline")),
        );
    });
    if tab == FindTab::Mark {
        ui.horizontal(|ui| {
            for style in 0..5 {
                let (rect, response) =
                    ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::click());
                ui.painter()
                    .circle_filled(rect.center(), 8.0, app.theme.marks[style].to_opaque());
                if app.find.mark_style == style {
                    ui.painter().circle_stroke(
                        rect.center(),
                        11.0,
                        Stroke::new(2.0, app.theme.text),
                    );
                }
                if response.clicked() {
                    app.find.mark_style = style;
                }
            }
        });
    }
}

fn buttons(app: &mut App, ui: &mut Ui, tab: FindTab) {
    let plain = |ui: &mut Ui, label: &str| {
        ui.add(Button::new(label).min_size(vec2(0.0, 30.0)))
            .clicked()
    };
    ui.horizontal_wrapped(|ui| match tab {
        FindTab::Find => {
            if primary(ui, app, t!("find.next"), true) {
                app.find_step(!app.find.backward);
            }
            if plain(ui, t!("find.count_button")) {
                app.count_matches();
            }
            if plain(ui, t!("find.all_current")) {
                app.find_all(false);
            }
            if plain(ui, t!("find.all_open")) {
                app.find_all(true);
            }
        }
        FindTab::Replace => {
            if primary(ui, app, t!("find.replace"), true) {
                app.replace_one();
            }
            if plain(ui, t!("find.next")) {
                app.find_step(!app.find.backward);
            }
            if plain(ui, t!("find.replace_all")) {
                app.replace_all_current();
            }
            if plain(ui, t!("find.replace_open")) {
                if app.settings.confirm_replace_all {
                    app.dialogs.confirm_open_replace = true;
                } else {
                    app.replace_all_open();
                }
            }
        }
        FindTab::Files => {
            if primary(ui, app, t!("find.find_all"), true) {
                app.find_in_files(false);
            }
            if plain(ui, t!("find.replace_files")) && !app.find.query.pattern.is_empty() {
                app.dialogs.confirm_file_replace = true;
            }
        }
        FindTab::Mark => {
            if primary(ui, app, t!("find.mark_all"), true) {
                app.mark_all();
            }
            if plain(ui, t!("find.clear_marks"))
                && let Some(open) = app.current_mut()
            {
                open.doc.clear_marks(None);
            }
        }
    });
}

fn incremental(app: &mut App, ctx: &egui::Context) {
    if !app.find.incremental {
        return;
    }
    let focus = std::mem::take(&mut app.find.focus);
    let frame = Frame::new()
        .fill(app.theme.raised)
        .stroke(Stroke::new(1.0, app.theme.border))
        .corner_radius(CornerRadius::same(10))
        .shadow(ctx.global_style().visuals.popup_shadow)
        .inner_margin(Margin::symmetric(10, 8));
    egui::Area::new(egui::Id::unique("incremental"))
        .anchor(Align2::RIGHT_TOP, vec2(-28.0, 126.0))
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    super::super::icons::draw(ui, Icon::Search, 18.0, app.theme.muted);
                    let response = ui.add(
                        TextEdit::singleline(&mut app.find.query.pattern)
                            .desired_width(220.0)
                            .margin(vec2(8.0, 5.0)),
                    );
                    if focus {
                        response.request_focus();
                    }
                    if response.changed() {
                        let origin = app
                            .current()
                            .map(|d| d.doc.selections(app.focused).primary().start());
                        app.find_from(true, origin);
                    }
                    if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        app.find_step(!ui.input(|i| i.modifiers.shift));
                        response.request_focus();
                    }
                    if IconButton::new(Icon::ArrowUp, t!("find.previous"))
                        .size(26.0)
                        .show(ui)
                        .clicked()
                    {
                        app.find_step(false);
                    }
                    if IconButton::new(Icon::ArrowDown, t!("find.next"))
                        .size(26.0)
                        .show(ui)
                        .clicked()
                    {
                        app.find_step(true);
                    }
                    ui.checkbox(&mut app.find.query.match_case, "Aa")
                        .on_hover_text(t!("find.match_case"));
                    let escape = ui.input(|i| i.key_pressed(Key::Escape));
                    if IconButton::new(Icon::Close, t!("window.close"))
                        .size(26.0)
                        .show(ui)
                        .clicked()
                        || escape
                    {
                        app.find.incremental = false;
                        app.find.dismiss_highlight();
                        app.focus_editor = true;
                    }
                });
                if let Some((Tone::Error, message)) = &app.find.message {
                    ui.colored_label(app.theme.danger, message);
                }
            });
        });
}
