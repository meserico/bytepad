use super::{footer, primary, secondary, window};
use crate::{
    app::{App, Tone, files::file_name, jobs::Purpose},
    command::Action,
    plugins::permission_label,
    ui::{
        muted,
        theme::{self, Theme},
        widgets::{link, switch},
    },
};
use bytepad_i18n::{arrange, t};
use bytepad_plugin_runtime::PluginEntry;
use eframe::egui::{self, CornerRadius, Frame, Margin, RichText, ScrollArea, Ui, vec2};
use std::path::PathBuf;

enum Change {
    Toggle(String, bool),
    Remove(PathBuf),
}

pub fn show(app: &mut App, ctx: &egui::Context) -> bool {
    window(app, ctx, "plugins", t!("plugin.title"), 660.0, |app, ui| {
        ui.add(egui::Label::new(t!("plugin.intro")).wrap());
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui
                .checkbox(&mut app.settings.plugins_enabled, t!("plugin.enable"))
                .changed()
            {
                app.load_plugins();
            }
            let focus = app.dialogs.focus;
            let field = egui::TextEdit::singleline(&mut app.dialogs.text)
                .hint_text(t!("plugin.search"))
                .desired_width(f32::INFINITY)
                .margin(vec2(8.0, 6.0));
            let response = ui.add(field);
            if focus {
                response.request_focus();
            }
        });
        ui.add_space(6.0);
        let change = list(app, ui, ctx.content_rect().height() - 290.0);
        match change {
            Some(Change::Toggle(id, on)) => app.set_plugin_enabled(&id, on),
            Some(Change::Remove(folder)) => {
                if let Err(error) = trash::delete(folder) {
                    app.toast(Tone::Error, error.to_string());
                }
                app.load_plugins();
            }
            None => {}
        }
        footer(ui, |ui| {
            if primary(ui, app, t!("plugin.install"), true) {
                app.jobs.pick(Purpose::InstallPlugin, None, None);
            }
            if secondary(ui, t!("plugin.restart")) {
                app.load_plugins();
            }
            if secondary(ui, Action::OpenPluginsFolder.label()) {
                app.run(ctx, Action::OpenPluginsFolder.into());
            }
        });
        true
    })
}

fn list(app: &App, ui: &mut Ui, room: f32) -> Option<Change> {
    let registry = &app.plugins.registry;
    let wanted = app.dialogs.text.trim().to_lowercase();
    let matches = |entry: &&PluginEntry| {
        let texts = [entry.name(), entry.description(), entry.manifest.id.as_str()];
        wanted.is_empty() || texts.iter().any(|text| text.to_lowercase().contains(&wanted))
    };
    let mut change = None;
    ScrollArea::vertical()
        .max_height(room.max(120.0))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for (builtin, title) in [(false, t!("plugin.installed")), (true, t!("plugin.included"))] {
                let mut entries: Vec<_> = registry
                    .entries
                    .iter()
                    .filter(|e| e.builtin == builtin)
                    .filter(matches)
                    .collect();
                entries.sort_by_key(|entry| entry.name().to_lowercase());
                if entries.is_empty() && (builtin || !wanted.is_empty()) {
                    continue;
                }
                ui.add_space(4.0);
                crate::ui::heading(ui, title);
                if entries.is_empty() {
                    muted(ui, t!("plugin.none"));
                }
                for entry in entries {
                    change = card(&app.theme, ui, entry).or(change.take());
                }
            }
            for (folder, error) in &registry.invalid {
                ui.label(RichText::new(file_name(folder)).strong());
                ui.colored_label(app.theme.danger, t!("plugin.invalid", error = error));
            }
        });
    change
}

fn card(theme: &Theme, ui: &mut Ui, entry: &PluginEntry) -> Option<Change> {
    let mut change = None;
    let manifest = &entry.manifest;
    let frame = Frame::new()
        .fill(theme.surface)
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin::symmetric(12, 9));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.horizontal(|ui| {
            let name = arrange(entry.name());
            ui.label(RichText::new(name.as_ref()).strong().size(13.5));
            if !entry.builtin {
                muted(ui, manifest.version.as_str());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if switch(ui, theme, entry.enabled, &name).changed() {
                    change = Some(Change::Toggle(manifest.id.clone(), !entry.enabled));
                }
                if !entry.builtin && link(ui, theme, t!("panel.remove")) {
                    change = Some(Change::Remove(entry.folder.clone()));
                }
            });
        });
        if !entry.description().is_empty() {
            let text = RichText::new(arrange(entry.description()))
                .color(theme.muted)
                .size(12.5);
            ui.add(egui::Label::new(text).wrap());
        }
        for permission in &manifest.permissions {
            let text = RichText::new(format!("• {}", permission_label(*permission))).size(12.0);
            ui.label(text.color(theme.warning));
        }
        if let Some(error) = &entry.stopped {
            ui.colored_label(theme.danger, t!("plugin.invalid", error = error));
        }
    });
    change
}
