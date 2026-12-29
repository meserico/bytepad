use super::{icons, icons::Icon, menu, theme, window};
use crate::{app::App, command::Action};
use bytepad_core::text;
use bytepad_i18n::t;
use eframe::egui::{
    self, Align, CornerRadius, FontId, Layout, Panel, Response, ScrollArea, Sense, Ui, vec2,
};

fn cell(app: &App, ui: &mut Ui, label: &str, interactive: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::proportional(12.0),
        app.theme.muted,
    );
    let size = vec2(galley.size().x + 16.0, theme::BAR_HEIGHT - 6.0);
    let (rect, response) = ui.allocate_exact_size(
        size,
        if interactive {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, interactive, label));
    let active = interactive && response.hovered();
    if active {
        ui.painter()
            .rect_filled(rect, theme::RADIUS_SMALL, app.theme.hover());
    }
    let color = if active {
        app.theme.text
    } else {
        app.theme.muted
    };
    let at = egui::pos2(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0);
    ui.painter()
        .galley_with_override_text_color(at, galley, color);
    response
}

fn popup(response: &Response, contents: impl FnOnce(&mut Ui)) {
    egui::Popup::menu(response)
        .align(egui::RectAlign::TOP_START)
        .show(|ui| {
            menu::prepare(ui);
            ScrollArea::vertical().max_height(520.0).show(ui, contents);
        });
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let radius = window::radius(ui.ctx());
    let frame = egui::Frame::new()
        .fill(app.theme.surface)
        .corner_radius(CornerRadius {
            nw: 0,
            ne: 0,
            sw: radius,
            se: radius,
        })
        .inner_margin(egui::Margin::symmetric(10, 0));
    let Some(open) = app.current() else { return };
    let doc = &open.doc;
    let pane = app.focused;
    let selection = doc.selections(pane);
    let head = selection.primary().head.min(doc.len());
    let line = doc.rope().char_to_line(head);
    let column = text::visual_column(doc.rope(), head, app.indent().width);
    let language = open
        .language()
        .map_or(t!("plain_text"), |l| l.name())
        .to_owned();
    let encoding = doc.encoding.label;
    let eol = doc.eol;
    let position = t!("status.position", line = line + 1, column = column + 1);
    let size = t!(
        "status.size",
        chars = doc.len(),
        lines = doc.rope().len_lines()
    );
    let selected = (!selection.is_empty() || selection.is_multiple()).then(|| {
        let chars: usize = selection.iter().map(|s| s.len()).sum();
        if selection.is_multiple() {
            t!("status.carets", count = selection.len(), chars = chars)
        } else {
            let range = selection.primary();
            let lines =
                doc.rope().char_to_line(range.end()) - doc.rope().char_to_line(range.start()) + 1;
            t!("status.selected", chars = chars, lines = lines)
        }
    });
    let read_only = doc.is_read_only();
    Panel::bottom("status")
        .exact_size(theme::BAR_HEIGHT)
        .resizable(false)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let mode = if app.overtype {
                    t!("status.overtype")
                } else {
                    t!("status.insert")
                };
                if cell(app, ui, mode, true).clicked() {
                    app.overtype = !app.overtype;
                    app.focus_editor = true;
                }
                if app.settings.zoom != 0 {
                    let percent = app.settings.editor_font_size() / app.settings.font_size * 100.0;
                    if cell(app, ui, &format!("{percent:.0}%"), true).clicked() {
                        app.settings.zoom = 0;
                    }
                }
                let response = cell(app, ui, encoding, true);
                popup(&response, |ui| menu::encodings(app, ui));
                let label = match eol {
                    text::Eol::Crlf => "CRLF",
                    text::Eol::Lf => "LF",
                    text::Eol::Cr => "CR",
                };
                let response = cell(app, ui, label, true);
                popup(&response, |ui| {
                    for action in [Action::EolCrlf, Action::EolLf, Action::EolCr] {
                        menu::action_item(app, ui, action);
                    }
                });
                let response = cell(app, ui, &language, true);
                popup(&response, |ui| menu::languages(app, ui));
                if cell(app, ui, &position, true).clicked() {
                    app.run(&ui.ctx().clone(), Action::GoTo.into());
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if app.recorder.active {
                        icons::draw(ui, Icon::Record, 16.0, app.theme.danger);
                        cell(
                            app,
                            ui,
                            &t!("status.recording", count = app.recorder.steps.len()),
                            false,
                        );
                    }
                    if read_only {
                        icons::draw(ui, Icon::Lock, 14.0, app.theme.warning);
                        cell(app, ui, Action::ReadOnly.label(), false);
                    }
                    cell(app, ui, &selected.unwrap_or(size), false);
                    if let Some(status) = app.plugins.as_ref().and_then(|p| p.status.clone()) {
                        cell(app, ui, &status, false);
                    }
                });
            });
        });
}
