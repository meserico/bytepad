use super::{
    icons::{Icon, IconButton},
    menu, theme,
};
use crate::app::App;
use bytepad_core::document::Pane;
use bytepad_i18n::t;
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Rect, ScrollArea, Sense, Stroke, Ui, Vec2, pos2, vec2,
};

const MAX_WIDTH: f32 = 240.0;

pub fn show(app: &mut App, ui: &mut Ui, pane: Pane) {
    let (bar, background) = ui.allocate_exact_size(
        vec2(ui.available_width(), theme::TAB_HEIGHT),
        Sense::click(),
    );
    ui.painter().rect_filled(bar, 0.0, app.theme.surface);
    ui.painter().hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, app.theme.border),
    );
    if background.double_clicked() {
        app.focused = pane;
        app.new_document();
    }
    let tabs = app.panes[pane as usize].tabs.clone();
    let active = app.panes[pane as usize].active;
    let mut select = None;
    let mut close = None;
    let mut drop_at = None;
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar)
            .layout(egui::Layout::left_to_right(egui::Align::Min)),
    );
    let ui = &mut child;
    ui.set_clip_rect(bar.intersect(ui.clip_rect()));
    let reveal = std::mem::take(&mut app.panes[pane as usize].reveal_tab);
    let scroll = ScrollArea::horizontal()
        .id_salt(("tabs", pane))
        .max_width(bar.width() - 74.0)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    scroll.show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (index, id) in tabs.iter().enumerate() {
            let Some(open) = app.docs.get(id) else {
                continue;
            };
            let doc = &open.doc;
            let is_active = index == active;
            let highlight = is_active && app.focused == pane;
            let color = if is_active {
                app.theme.text
            } else {
                app.theme.muted
            };
            let galley = ui.painter().layout(
                doc.title.clone(),
                FontId::proportional(13.0),
                color,
                f32::INFINITY,
            );
            let text_width = galley.size().x.min(MAX_WIDTH);
            let (rect, response) = ui.allocate_exact_size(
                vec2(text_width + 62.0, theme::TAB_HEIGHT),
                Sense::click_and_drag(),
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, true, is_active, doc.title.as_str())
            });
            if is_active && reveal {
                response.scroll_to_me(None);
            }
            let painter = ui.painter();
            if is_active {
                let body = rect.with_min_y(rect.top() + 3.0);
                painter.rect_filled(
                    body,
                    CornerRadius {
                        nw: 8,
                        ne: 8,
                        sw: 0,
                        se: 0,
                    },
                    app.theme.editor,
                );
            } else if response.hovered() {
                painter.rect_filled(
                    rect.shrink2(vec2(2.0, 4.0)),
                    theme::RADIUS_SMALL,
                    app.theme.hover(),
                );
            }
            if let Some([r, g, b]) = doc.color.and_then(|c| menu::TAB_COLORS.get(usize::from(c))) {
                let strip =
                    Rect::from_min_size(rect.min + vec2(8.0, 4.0), vec2(rect.width() - 16.0, 3.0));
                painter.rect_filled(strip, 2.0, Color32::from_rgb(*r, *g, *b));
            } else if highlight {
                let strip =
                    Rect::from_min_size(rect.min + vec2(10.0, 3.0), vec2(rect.width() - 20.0, 2.0));
                painter.rect_filled(strip, 1.0, app.theme.accent);
            }
            let icon_area = Rect::from_center_size(
                pos2(rect.left() + 18.0, rect.center().y),
                Vec2::splat(15.0),
            );
            let icon = if doc.is_read_only() {
                Icon::Lock
            } else if doc.pinned {
                Icon::Pin
            } else {
                Icon::File
            };
            icon.paint(
                painter,
                icon_area,
                if doc.is_modified() {
                    app.theme.warning
                } else {
                    color.gamma_multiply(0.8)
                },
            );
            let text_area = Rect::from_min_size(
                pos2(rect.left() + 31.0, rect.top()),
                vec2(text_width, rect.height()),
            );
            painter
                .with_clip_rect(text_area.intersect(painter.clip_rect()))
                .galley(
                    pos2(text_area.left(), rect.center().y - galley.size().y / 2.0),
                    galley,
                    color,
                );
            let button = Rect::from_center_size(
                pos2(rect.right() - 16.0, rect.center().y),
                Vec2::splat(18.0),
            );
            let closer = ui.interact(button, response.id.with("close"), Sense::click());
            closer.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, t!("window.close"))
            });
            let hovered = response.hovered() || closer.hovered();
            if closer.hovered() {
                ui.painter().rect_filled(button, 5.0, app.theme.hover());
            }
            if doc.is_modified() && !closer.hovered() {
                ui.painter()
                    .circle_filled(button.center(), 4.0, app.theme.warning);
            } else if hovered || is_active {
                Icon::Close.paint(ui.painter(), button.shrink(1.0), app.theme.muted);
            }
            if closer.clicked() || response.middle_clicked() {
                close = Some(index);
            } else if response.clicked() || response.drag_started() || response.secondary_clicked()
            {
                select = Some(index);
            }
            if response.dragged() {
                response.dnd_set_drag_payload((pane, index));
            }
            if let Some(payload) = response.dnd_hover_payload::<(Pane, usize)>() {
                let after = ui
                    .input(|i| i.pointer.hover_pos())
                    .is_some_and(|p| p.x > rect.center().x);
                let x = if after { rect.right() } else { rect.left() };
                if *payload != (pane, index) {
                    ui.painter().vline(
                        x,
                        rect.y_range().shrink(5.0),
                        Stroke::new(2.0, app.theme.accent),
                    );
                }
                if let Some(from) = response.dnd_release_payload::<(Pane, usize)>() {
                    let mut to = index + usize::from(after);
                    if from.0 == pane && from.1 < to {
                        to -= 1;
                    }
                    drop_at = Some((*from, (pane, to)));
                }
            }
            let tooltip = doc
                .path
                .as_ref()
                .map_or_else(|| doc.title.clone(), |p| p.display().to_string());
            let dragging = response.dragged();
            response.context_menu(|ui| {
                menu::tab_context(app, ui);
            });
            if !dragging {
                response.on_hover_text(tooltip);
            }
        }
    });
    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.add_space(4.0);
        if IconButton::new(Icon::Plus, crate::command::Action::New.label())
            .size(26.0)
            .show(ui)
            .clicked()
        {
            app.focused = pane;
            app.new_document();
        }
        tab_list(app, ui, pane);
    });
    if let Some(index) = close {
        app.close_tab(pane, index);
    } else if let Some((from, to)) = drop_at {
        app.move_tab(from, to);
    } else if let Some(index) = select {
        app.activate(pane, index);
    }
}

fn tab_list(app: &mut App, ui: &mut Ui, pane: Pane) {
    let response = IconButton::new(Icon::ChevronDown, t!("tabs.list"))
        .size(26.0)
        .show(ui);
    egui::Popup::menu(&response).show(|ui| {
        menu::prepare(ui);
        ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
            let tabs = app.panes[pane as usize].tabs.clone();
            for (index, id) in tabs.iter().enumerate() {
                let Some(open) = app.docs.get(id) else {
                    continue;
                };
                let title = open.doc.title.clone();
                if menu::item(
                    ui,
                    &title,
                    "",
                    index == app.panes[pane as usize].active,
                    true,
                ) {
                    app.activate(pane, index);
                }
            }
        });
    });
}
