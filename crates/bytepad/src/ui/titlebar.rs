use super::{icons::Icon, logo, menu, window};
use crate::app::App;
use bytepad_i18n::t;
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Layout, Panel, Rect, Response, Role, Sense, Ui,
    Vec2, ViewportCommand, WidgetInfo, vec2,
};

const HEIGHT: f32 = 40.0;
const BUTTON: Vec2 = vec2(44.0, 40.0);

pub fn show(app: &mut App, ui: &mut Ui) {
    let radius = window::radius(ui.ctx());
    let corners = CornerRadius {
        nw: radius,
        ne: radius,
        sw: 0,
        se: 0,
    };
    let frame = egui::Frame::new()
        .fill(app.theme.surface)
        .corner_radius(corners);
    Panel::top("titlebar")
        .exact_size(HEIGHT)
        .resizable(false)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |ui| contents(app, ui));
}

fn contents(app: &mut App, ui: &mut Ui) {
    let rect = ui.max_rect();
    let background = ui.interact(rect, ui.scope_id().with("drag"), Sense::click_and_drag());
    if background.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if background.double_clicked() {
        window::toggle_maximized(ui.ctx());
    }
    let mac = cfg!(target_os = "macos");
    let mut left = rect.left();
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if mac {
                traffic_lights(app, ui);
            } else {
                ui.add_space(12.0);
                let (area, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                logo::paint(ui.painter(), area);
            }
            ui.add_space(8.0);
            menu::bar(app, ui, rect.right() - 210.0);
            left = ui.cursor().left();
        },
    );
    let mut right = rect.right();
    if !mac {
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                window_buttons(app, ui);
                right = ui.cursor().right();
            },
        );
    }
    let space = Rect::from_min_max(
        egui::pos2(left + 12.0, rect.top()),
        egui::pos2(right - 12.0, rect.bottom()),
    );
    if space.width() < 80.0 {
        return;
    }
    let Some(open) = app.current() else { return };
    let font = FontId::proportional(12.5);
    let folder = open
        .doc
        .path
        .as_deref()
        .and_then(|p| p.parent()?.file_name())
        .map(|n| n.to_string_lossy().into_owned());
    let title = match folder {
        Some(folder) => format!("{} — {folder}", open.doc.title),
        None => open.doc.title.clone(),
    };
    let galley = ui.painter().layout_no_wrap(title, font, app.theme.muted);
    let wanted = rect.center().x - galley.size().x / 2.0;
    let x = wanted.clamp(
        space.left(),
        (space.right() - galley.size().x).max(space.left()),
    );
    let at = egui::pos2(x, rect.center().y - galley.size().y / 2.0);
    ui.painter()
        .with_clip_rect(space)
        .galley(at, galley, app.theme.muted);
}

fn button(ui: &mut Ui, label: &str, size: Vec2) -> (Rect, Response) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    (rect, response)
}

fn window_buttons(app: &App, ui: &mut Ui) {
    let expanded = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    let radius = window::radius(ui.ctx());
    let (rect, response) = button(ui, t!("window.close"), BUTTON);
    let mut color = app.theme.text;
    if response.hovered() {
        let corner = CornerRadius {
            ne: radius,
            ..CornerRadius::ZERO
        };
        ui.painter()
            .rect_filled(rect, corner, Color32::from_rgb(214, 48, 58));
        color = Color32::WHITE;
    }
    Icon::Close.paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(18.0)),
        color,
    );
    if response.clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }
    let (icon, label) = if expanded {
        (Icon::Restore, t!("window.restore"))
    } else {
        (Icon::Maximize, t!("window.maximize"))
    };
    if plain(app, ui, icon, label).clicked() {
        window::toggle_maximized(ui.ctx());
    }
    if plain(app, ui, Icon::Minimize, t!("window.minimize")).clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
    }
}

fn plain(app: &App, ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let (rect, response) = button(ui, label, BUTTON);
    if response.hovered() {
        ui.painter().rect_filled(rect, 0.0, app.theme.hover());
    }
    icon.paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(18.0)),
        app.theme.text,
    );
    response
}

fn traffic_lights(app: &App, ui: &mut Ui) {
    ui.add_space(12.0);
    let hovered =
        ui.rect_contains_pointer(Rect::from_min_size(ui.cursor().min, vec2(66.0, HEIGHT)));
    let active = ui.input(|i| i.focused);
    let lights = [
        (
            Color32::from_rgb(255, 95, 87),
            Icon::Close,
            t!("window.close"),
        ),
        (
            Color32::from_rgb(254, 188, 46),
            Icon::Minimize,
            t!("window.minimize"),
        ),
        (
            Color32::from_rgb(40, 200, 64),
            Icon::Plus,
            t!("window.maximize"),
        ),
    ];
    for (color, icon, label) in lights {
        let (rect, response) = button(ui, label, vec2(20.0, 20.0));
        let fill = if active || hovered {
            color
        } else {
            app.theme.border
        };
        ui.painter().circle_filled(rect.center(), 6.0, fill);
        if hovered {
            icon.paint(
                ui.painter(),
                Rect::from_center_size(rect.center(), Vec2::splat(11.0)),
                Color32::from_black_alpha(150),
            );
        }
        if response.clicked() {
            match icon {
                Icon::Close => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
                Icon::Minimize => ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true)),
                _ => window::toggle_maximized(ui.ctx()),
            }
        }
    }
}
