use crate::{
    app::App,
    ui::widgets::{self, draw_all},
};
use bytepad_i18n::{arrange, t};
use bytepad_plugin::Event;
use eframe::egui::{self, RichText, ScrollArea, Ui, vec2};

pub fn show(app: &mut App, ui: &mut Ui) {
    if app.plugins.panels.is_empty() {
        super::super::muted(ui, t!("plugin.no_panels"));
        return;
    }
    let theme = app.theme.clone();
    let mut panels = std::mem::take(&mut app.plugins.panels);
    let mut events: Vec<(String, String, widgets::Outcome)> = Vec::new();
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for panel in &mut panels {
            let id = ui.make_persistent_id((&panel.plugin, &panel.id));
            egui::CollapsingHeader::new(RichText::new(arrange(&panel.title)).strong())
                .id_salt(id)
                .default_open(true)
                .show_unindented(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    let outcome = draw_all(ui, &theme, &mut panel.widgets, false);
                    events.push((panel.plugin.clone(), panel.id.clone(), outcome));
                });
        }
    });
    app.plugins.panels = panels;
    for (plugin, panel, outcome) in events {
        if let Some((widget, value)) = outcome {
            app.send_to_plugin(&plugin, Event::Panel { panel, widget, value });
        }
    }
}
