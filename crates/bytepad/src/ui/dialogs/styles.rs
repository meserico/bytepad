use super::{footer, labelled, secondary, window};
use crate::{
    app::App,
    command::Command,
    ui::theme::{self, StyleOverride, Theme},
};
use bytepad_i18n::t;
use bytepad_syntax::Style;
use eframe::egui::{self, Color32, ScrollArea, vec2};

#[derive(Default)]
pub struct State {
    selected: usize,
}

pub fn label(style: Style) -> &'static str {
    bytepad_i18n::tr(match style {
        Style::Default => "style.default",
        Style::Comment => "style.comment",
        Style::DocComment => "style.doc_comment",
        Style::Keyword => "style.keyword",
        Style::Keyword2 => "style.keyword2",
        Style::Type => "style.type",
        Style::Builtin => "style.builtin",
        Style::String => "style.string",
        Style::Character => "style.character",
        Style::Escape => "style.escape",
        Style::Number => "style.number",
        Style::Operator => "style.operator",
        Style::Preprocessor => "style.preprocessor",
        Style::Function => "style.function",
        Style::Variable => "style.variable",
        Style::Constant => "style.constant",
        Style::Tag => "style.tag",
        Style::Attribute => "style.attribute",
        Style::Entity => "style.entity",
        Style::Heading => "style.heading",
        Style::Emphasis => "style.emphasis",
        Style::Strong => "style.strong",
        Style::Link => "style.link",
        Style::Inserted => "style.inserted",
        Style::Deleted => "style.deleted",
        Style::Changed => "style.changed",
        Style::Label => "style.label",
        Style::Regex => "style.regex",
        Style::Error => "style.error",
        Style::User1 => "style.user1",
        Style::User2 => "style.user2",
        Style::User3 => "style.user3",
        Style::User4 => "style.user4",
    })
}

fn color_row(
    ui: &mut egui::Ui,
    title: &str,
    current: Color32,
    custom: &mut Option<[u8; 3]>,
) -> bool {
    let mut changed = false;
    labelled(ui, title, |ui| {
        let mut rgb = custom.unwrap_or([current.r(), current.g(), current.b()]);
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            *custom = Some(rgb);
            changed = true;
        }
        if custom.is_some() && ui.button(t!("style.inherit")).clicked() {
            *custom = None;
            changed = true;
        }
    });
    changed
}

pub fn show(app: &mut App, ctx: &egui::Context) -> bool {
    window(app, ctx, "styles", t!("style.title"), 620.0, |app, ui| {
        labelled(ui, t!("menu.theme"), |ui| {
            let current = theme::list()
                .find(|t| t.0 == app.settings.theme)
                .map_or("", |t| t.1);
            egui::ComboBox::from_id_salt("theme")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for (id, name, _) in theme::list() {
                        if ui
                            .selectable_label(app.settings.theme == id, name)
                            .clicked()
                        {
                            app.run(ctx, Command::SetTheme(id.into()));
                        }
                    }
                });
        });
        ui.add_space(8.0);
        let id = app.settings.theme.clone();
        let mut overrides = app.settings.styles.get(&id).cloned().unwrap_or_default();
        let mut changed = false;
        ui.horizontal_top(|ui| {
            ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(230.0);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for (index, style) in Style::ALL.iter().enumerate() {
                        let token = app.theme.token(*style);
                        let mut text = egui::RichText::new(label(*style)).color(token.color);
                        if token.italic {
                            text = text.italics();
                        }
                        if ui
                            .selectable_label(app.dialogs.styles.selected == index, text)
                            .clicked()
                        {
                            app.dialogs.styles.selected = index;
                        }
                    }
                })
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                let style = Style::ALL[app.dialogs.styles.selected];
                let token = app.theme.token(style);
                super::super::heading(ui, label(style));
                ui.add_space(6.0);
                let mut entry: StyleOverride =
                    overrides.get(style.key()).cloned().unwrap_or_default();
                changed |= color_row(ui, t!("style.foreground"), token.color, &mut entry.color);
                changed |= color_row(
                    ui,
                    t!("style.background"),
                    app.theme.editor,
                    &mut entry.background,
                );
                for (title, value, field) in [
                    (t!("style.bold"), token.bold, &mut entry.bold),
                    (t!("style.italic"), token.italic, &mut entry.italic),
                    (t!("style.underline"), token.underline, &mut entry.underline),
                ] {
                    let mut on = value;
                    if ui.checkbox(&mut on, title).changed() {
                        *field = Some(on);
                        changed = true;
                    }
                }
                if changed {
                    if entry == StyleOverride::default() {
                        overrides.remove(style.key());
                    } else {
                        overrides.insert(style.key().into(), entry);
                    }
                }
                ui.add_space(10.0);
                let sample = egui::RichText::new("fn sample() { 42 }")
                    .monospace()
                    .size(16.0)
                    .color(token.color);
                egui::Frame::new()
                    .fill(app.theme.editor)
                    .corner_radius(8)
                    .inner_margin(vec2(14.0, 10.0))
                    .show(ui, |ui| ui.label(sample));
            });
        });
        footer(ui, |ui| {
            if secondary(ui, t!("style.reset")) {
                overrides.clear();
                changed = true;
            }
        });
        if changed {
            app.settings.styles.insert(id.clone(), overrides);
            app.settings.styles.retain(|_, o| !o.is_empty());
            app.theme = Theme::load(&id, app.settings.styles.get(&id));
        }
        true
    })
}
