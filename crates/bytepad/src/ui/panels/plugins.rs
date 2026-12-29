use crate::app::App;
use bytepad_i18n::t;
use bytepad_plugin::{Event, Value, Widget};
use eframe::egui::{self, RichText, ScrollArea, TextEdit, Ui, vec2};

pub fn show(app: &mut App, ui: &mut Ui) {
    if app.plugins.panels.is_empty() {
        super::super::muted(ui, t!("plugin.no_panels"));
        return;
    }
    let mut panels = std::mem::take(&mut app.plugins.panels);
    let mut events = Vec::new();
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for panel in &mut panels {
            let id = ui.make_persistent_id((&panel.plugin, &panel.id));
            egui::CollapsingHeader::new(RichText::new(&panel.title).strong())
                .id_salt(id)
                .default_open(true)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for (index, widget) in panel.widgets.iter_mut().enumerate() {
                        let outcome = ui.push_id(index, |ui| draw(ui, widget)).inner;
                        if let Some((widget, value)) = outcome {
                            let panel_id = panel.id.clone();
                            events.push((
                                panel.plugin.clone(),
                                Event::Panel {
                                    panel: panel_id,
                                    widget,
                                    value,
                                },
                            ));
                        }
                    }
                });
        }
    });
    app.plugins.panels = panels;
    for (plugin, event) in events {
        app.send_to_plugin(&plugin, event);
    }
}

fn draw(ui: &mut Ui, widget: &mut Widget) -> Option<(String, Value)> {
    match widget {
        Widget::Heading(text) => {
            super::super::heading(ui, text);
        }
        Widget::Label(text) => {
            ui.add(egui::Label::new(text.as_str()).wrap());
        }
        Widget::Separator => {
            ui.separator();
        }
        Widget::Button { id, label } => {
            if ui.button(label.as_str()).clicked() {
                return Some((id.clone(), Value::Clicked));
            }
        }
        Widget::Input { id, label, value } => {
            super::super::muted(ui, label.as_str());
            let field = TextEdit::singleline(value)
                .desired_width(f32::INFINITY)
                .margin(vec2(8.0, 5.0));
            if ui.add(field).lost_focus() {
                return Some((id.clone(), Value::Text(value.clone())));
            }
        }
        Widget::Checkbox { id, label, value } => {
            if ui.checkbox(value, label.as_str()).changed() {
                return Some((id.clone(), Value::Checked(*value)));
            }
        }
        Widget::List { id, items, selected } => {
            for (index, item) in items.iter().enumerate() {
                if ui.selectable_label(*selected == Some(index), item).clicked() {
                    *selected = Some(index);
                    return Some((id.clone(), Value::Selected(index)));
                }
            }
        }
    }
    None
}
