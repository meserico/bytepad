pub mod dialogs;
pub mod fonts;
pub mod icons;
pub mod logo;
pub mod menu;
pub mod panels;
pub mod status;
pub mod tabs;
pub mod theme;
pub mod titlebar;
pub mod toasts;
pub mod toolbar;
pub mod widgets;
pub mod window;

use eframe::egui::{Response, RichText, Ui};

pub fn heading(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text).size(14.0).strong())
}

pub fn muted(ui: &mut Ui, text: impl Into<String>) -> Response {
    let color = ui.visuals().weak_text_color();
    ui.label(RichText::new(text).color(color).size(12.0))
}
