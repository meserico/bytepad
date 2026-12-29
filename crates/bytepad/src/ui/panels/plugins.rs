use crate::{
    app::App,
    ui::widgets::{self, Pass, draw_all},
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
        contained(ui, |ui| {
            for panel in &mut panels {
                let id = ui.make_persistent_id((&panel.plugin, &panel.id));
                egui::CollapsingHeader::new(RichText::new(arrange(&panel.title)).strong())
                    .id_salt(id)
                    .default_open(true)
                    .show_unindented(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        let outcome = draw_all(
                            ui,
                            &theme,
                            &mut panel.widgets,
                            &mut Pass {
                                live: true,
                                focus: false,
                            },
                        );
                        events.push((panel.plugin.clone(), panel.id.clone(), outcome));
                    });
            }
        });
    });
    app.plugins.panels = panels;
    for (plugin, panel, outcome) in events {
        if let Some((widget, value)) = outcome {
            app.send_to_plugin(&plugin, Event::Panel { panel, widget, value });
        }
    }
}

fn contained(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let area = ui.available_rect_before_wrap();
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.set_clip_rect(ui.clip_rect().intersect(egui::Rect::everything_left_of(area.right())));
    contents(&mut child);
    let height = child.min_rect().height();
    ui.allocate_space(vec2(area.width(), height));
}
