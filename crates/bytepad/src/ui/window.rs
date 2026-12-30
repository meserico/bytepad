use super::theme::WINDOW_RADIUS;
use crate::{app::App, shadow::Appearance};
use eframe::Storage;
use eframe::egui::{
    self, CornerRadius, CursorIcon, Rect, ResizeDirection, Sense, Stroke, StrokeKind, Ui, UiBuilder, ViewportBuilder,
    ViewportCommand, pos2,
};
use std::num::NonZeroUsize;

const EDGE: f32 = 5.0;
const CORNER: f32 = 14.0;

pub fn viewport(builder: ViewportBuilder) -> ViewportBuilder {
    if cfg!(target_os = "macos") {
        builder
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
            .with_titlebar_buttons_shown(false)
            .with_transparent(true)
    } else {
        builder.with_decorations(false).with_transparent(true)
    }
}

pub fn context(zoom: f32) -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(false);
    ctx.options_mut(|options| {
        options.max_passes = NonZeroUsize::MIN.saturating_add(1);
        options.zoom_factor = zoom;
    });
    ctx
}

#[derive(Default)]
pub struct Placement {
    pub minimized: bool,
    saved: Option<String>,
}

impl Placement {
    const KEY: &str = "window";

    pub fn restored(storage: Option<&dyn Storage>) -> Self {
        Self {
            minimized: false,
            saved: storage.and_then(|s| s.get_string(Self::KEY)),
        }
    }

    pub fn save(&mut self, storage: &mut dyn Storage) {
        if !self.minimized {
            self.saved = storage.get_string(Self::KEY);
            return;
        }
        match &self.saved {
            Some(place) => storage.set_string(Self::KEY, place.clone()),
            None => storage.remove_string(Self::KEY),
        }
    }
}

pub fn is_expanded(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false))
}

pub fn toggle_maximized(ctx: &egui::Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
}

pub fn radius(ctx: &egui::Context) -> u8 {
    if is_expanded(ctx) { 0 } else { WINDOW_RADIUS }
}

pub fn cast_shadow(app: &mut App, ctx: &egui::Context, rect: Rect) {
    let Some(shadow) = &mut app.shadow else { return };
    let appearance = (!is_expanded(ctx)).then(|| Appearance {
        size: rect.size() * ctx.zoom_factor(),
        focused: ctx.input(|i| i.focused),
    });
    shadow.update(appearance);
}

pub fn frame(app: &mut App, ui: &mut Ui, rect: Rect, contents: impl FnOnce(&mut App, &mut Ui)) {
    let ctx = ui.ctx().clone();
    let radius = CornerRadius::same(radius(&ctx));
    ui.painter().rect_filled(rect, radius, app.theme.surface);
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    contents(app, &mut child);
    if is_expanded(&ctx) {
        return;
    }
    ui.painter()
        .rect_stroke(rect, radius, Stroke::new(1.0, app.theme.border), StrokeKind::Inside);
    if !cfg!(target_os = "macos") {
        edges(ui, rect);
    }
}

fn edges(ui: &Ui, rect: Rect) {
    use ResizeDirection as D;
    let (l, r, t, b) = (rect.left(), rect.right(), rect.top(), rect.bottom());
    let area = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    let zones = [
        (
            area(l + CORNER, t, r - CORNER, t + EDGE),
            D::North,
            CursorIcon::ResizeNorth,
        ),
        (
            area(l + CORNER, b - EDGE, r - CORNER, b),
            D::South,
            CursorIcon::ResizeSouth,
        ),
        (
            area(l, t + CORNER, l + EDGE, b - CORNER),
            D::West,
            CursorIcon::ResizeWest,
        ),
        (
            area(r - EDGE, t + CORNER, r, b - CORNER),
            D::East,
            CursorIcon::ResizeEast,
        ),
        (
            area(l, t, l + CORNER, t + EDGE),
            D::NorthWest,
            CursorIcon::ResizeNorthWest,
        ),
        (
            area(l, t, l + EDGE, t + CORNER),
            D::NorthWest,
            CursorIcon::ResizeNorthWest,
        ),
        (
            area(r - CORNER, t, r, t + EDGE),
            D::NorthEast,
            CursorIcon::ResizeNorthEast,
        ),
        (
            area(r - EDGE, t, r, t + CORNER),
            D::NorthEast,
            CursorIcon::ResizeNorthEast,
        ),
        (
            area(l, b - EDGE, l + CORNER, b),
            D::SouthWest,
            CursorIcon::ResizeSouthWest,
        ),
        (
            area(l, b - CORNER, l + EDGE, b),
            D::SouthWest,
            CursorIcon::ResizeSouthWest,
        ),
        (
            area(r - CORNER, b - EDGE, r, b),
            D::SouthEast,
            CursorIcon::ResizeSouthEast,
        ),
        (
            area(r - EDGE, b - CORNER, r, b),
            D::SouthEast,
            CursorIcon::ResizeSouthEast,
        ),
    ];
    for (index, (zone, direction, cursor)) in zones.into_iter().enumerate() {
        let response = ui.interact(zone, ui.scope_id().with(("edge", index)), Sense::drag());
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        if response.contains_pointer() && ui.input(|i| i.pointer.primary_pressed()) {
            ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Memory(HashMap<String, String>);

    impl Storage for Memory {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.into(), value);
        }

        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }

        fn flush(&mut self) {}
    }

    #[test]
    fn a_minimized_window_keeps_its_last_place() {
        let mut storage = Memory::default();
        storage.set_string(Placement::KEY, "first".into());
        let mut placement = Placement::restored(Some(&storage));
        let mut close = |minimized, place: &str| {
            placement.minimized = minimized;
            storage.set_string(Placement::KEY, place.into());
            placement.save(&mut storage);
            storage.get_string(Placement::KEY)
        };
        assert_eq!(close(true, "hidden").as_deref(), Some("first"));
        assert_eq!(close(false, "second").as_deref(), Some("second"));
        assert_eq!(close(true, "hidden").as_deref(), Some("second"));
    }

    #[test]
    fn the_first_window_opens_with_the_chosen_zoom() {
        assert_eq!(context(1.5).zoom_factor(), 1.5);
    }
}
