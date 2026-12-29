use super::theme;
use crate::app::{App, Tone};
use eframe::egui::{
    self, Align2, CornerRadius, Frame, Margin, Order, RichText, Sense, Stroke, vec2,
};

pub fn show(app: &mut App, ctx: &egui::Context) {
    if app.toasts.is_empty() {
        return;
    }
    let theme = &app.theme;
    let mut dismissed = None;
    egui::Area::new(egui::Id::unique("toasts"))
        .order(Order::Tooltip)
        .anchor(Align2::RIGHT_BOTTOM, vec2(-20.0, -theme::BAR_HEIGHT - 16.0))
        .show(ctx, |ui| {
            ui.set_max_width(420.0);
            for (index, toast) in app.toasts.iter().enumerate() {
                let color = match toast.tone {
                    Tone::Info => theme.accent,
                    Tone::Success => theme.success,
                    Tone::Error => theme.danger,
                };
                let response = Frame::new()
                    .fill(theme.raised)
                    .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
                    .corner_radius(CornerRadius::same(theme::RADIUS))
                    .shadow(ctx.global_style().visuals.popup_shadow)
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 16.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 4.0, color);
                            ui.add(
                                egui::Label::new(RichText::new(&toast.text).color(theme.text))
                                    .wrap(),
                            );
                        });
                    })
                    .response
                    .interact(Sense::click());
                if response.clicked() {
                    dismissed = Some(index);
                }
            }
        });
    if let Some(index) = dismissed {
        app.toasts.remove(index);
    }
}
