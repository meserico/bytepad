use super::{
    super::{logo, muted},
    footer, primary,
    small::word_count,
    window,
};
use crate::{app::App, cli, command::Action, plugins};
use bytepad_i18n::t;
use eframe::egui::{self, Grid, RichText, ScrollArea, Sense, Ui, vec2};

fn table(ui: &mut Ui, id: &str, rows: &[(String, String)]) {
    Grid::new(id)
        .num_columns(2)
        .spacing(vec2(24.0, 7.0))
        .show(ui, |ui| {
            for (name, value) in rows {
                muted(ui, name.as_str());
                ui.add(egui::Label::new(value.as_str()).wrap().selectable(true));
                ui.end_row();
            }
        });
}

pub fn summary(app: &mut App, ctx: &egui::Context) -> bool {
    window(
        app,
        ctx,
        "summary",
        t!("summary.title"),
        440.0,
        |app, ui| {
            let Some(open) = app.current() else {
                return false;
            };
            let doc = &open.doc;
            let content = doc.text();
            let mut rows = Vec::new();
            if let Some(path) = &doc.path {
                rows.push((t!("summary.path").to_owned(), path.display().to_string()));
                if let Ok(meta) = std::fs::metadata(path) {
                    rows.push((t!("summary.disk_size").into(), meta.len().to_string()));
                    if let Some(modified) = meta
                        .modified()
                        .ok()
                        .and_then(|m| jiff::Timestamp::try_from(m).ok())
                    {
                        let local = modified.to_zoned(jiff::tz::TimeZone::system());
                        rows.push((
                            t!("summary.modified").into(),
                            local.strftime("%Y-%m-%d %H:%M:%S").to_string(),
                        ));
                    }
                }
            }
            rows.extend([
                (
                    t!("summary.characters").into(),
                    content
                        .chars()
                        .filter(|c| !matches!(c, '\n' | '\r'))
                        .count()
                        .to_string(),
                ),
                (t!("summary.words").into(), word_count(&content).to_string()),
                (
                    t!("summary.lines").into(),
                    doc.rope().len_lines().to_string(),
                ),
                (
                    t!("summary.bytes").into(),
                    doc.encoding.encode_lossy(&content).0.len().to_string(),
                ),
            ]);
            table(ui, "summary", &rows);
            true
        },
    )
}

pub fn plugins(app: &mut App, ctx: &egui::Context) -> bool {
    window(app, ctx, "plugins", t!("plugin.title"), 560.0, |app, ui| {
        ui.label(t!("plugin.intro"));
        ui.add_space(6.0);
        let mut enabled = app.settings.plugins_enabled;
        if ui.checkbox(&mut enabled, t!("plugin.enable")).changed() {
            app.settings.plugins_enabled = enabled;
            restart(app, ctx);
        }
        let installed = plugins::installed(&app.paths);
        if installed.is_empty() {
            muted(ui, t!("plugin.none"));
        }
        ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            Grid::new("plugins")
                .num_columns(3)
                .striped(true)
                .spacing(vec2(20.0, 8.0))
                .show(ui, |ui| {
                    for name in &installed {
                        let loaded = app.plugins.as_ref().and_then(|p| {
                            p.list()
                                .iter()
                                .find(|i| i.file.contains(name.as_str()))
                                .cloned()
                        });
                        let failed = app.plugins.as_ref().and_then(|p| {
                            p.failures
                                .iter()
                                .find(|f| f.0.contains(name.as_str()))
                                .cloned()
                        });
                        ui.label(RichText::new(name).strong());
                        match (&loaded, &failed) {
                            (Some(info), _) => {
                                muted(ui, info.version.clone().unwrap_or_default());
                                ui.colored_label(app.theme.success, t!("plugin.loaded"));
                            }
                            (None, Some((_, reason))) => {
                                muted(ui, "");
                                ui.colored_label(app.theme.danger, reason);
                            }
                            _ => {
                                muted(ui, "");
                                muted(ui, t!("plugin.stopped"));
                            }
                        }
                        ui.end_row();
                    }
                });
        });
        if plugins::host_path().is_none() {
            ui.colored_label(app.theme.warning, t!("plugin.no_host"));
        }
        if !cfg!(windows) {
            ui.add_space(6.0);
            let launcher = plugins::find_launcher(&app.settings);
            muted(ui, t!("plugin.launcher_hint"));
            ui.horizontal(|ui| {
                match launcher {
                    Some(path) => ui.label(path.display().to_string()),
                    None => ui.colored_label(app.theme.warning, t!("plugin.no_launcher")),
                };
                if ui.button(t!("find.browse")).clicked() {
                    app.jobs
                        .pick(crate::app::jobs::Purpose::PluginLauncher, None, None);
                }
            });
        }
        footer(ui, |ui| {
            if primary(ui, app, t!("plugin.restart"), true) {
                restart(app, ctx);
            }
            if super::secondary(ui, Action::OpenPluginsFolder.label()) {
                app.run(ctx, Action::OpenPluginsFolder.into());
            }
        });
        true
    })
}

fn restart(app: &mut App, ctx: &egui::Context) {
    if let Some(running) = app.plugins.take() {
        running.stop();
    }
    if app.settings.plugins_enabled {
        app.plugins = plugins::PluginHost::start(&app.paths, &app.settings, app.theme.dark, ctx);
    }
    let journal = app.plugins.is_some();
    for open in app.docs.values_mut() {
        open.doc.enable_journal(journal);
    }
}

pub fn command_line(app: &mut App, ctx: &egui::Context) -> bool {
    window(app, ctx, "cli", t!("cli.title"), 560.0, |_, ui| {
        ui.label(RichText::new("bytepad [options] [file[:line[:column]]]…").monospace());
        ui.add_space(8.0);
        Grid::new("cli")
            .num_columns(2)
            .spacing(vec2(24.0, 7.0))
            .show(ui, |ui| {
                for (option, key) in cli::OPTIONS {
                    ui.label(RichText::new(*option).monospace());
                    ui.label(bytepad_i18n::tr(key));
                    ui.end_row();
                }
            });
        true
    })
}

pub fn debug_rows(app: &App, ctx: &egui::Context) -> Vec<(String, String)> {
    let scale = ctx.pixels_per_point();
    vec![
        ("BytePad".into(), env!("CARGO_PKG_VERSION").into()),
        (
            "OS".into(),
            format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        ),
        (
            "Session".into(),
            std::env::var("XDG_SESSION_TYPE").unwrap_or_default(),
        ),
        ("Scale".into(), format!("{scale:.2}")),
        ("Locale".into(), bytepad_i18n::current().code.into()),
        ("Config".into(), app.paths.config.display().to_string()),
        ("Data".into(), app.paths.data.display().to_string()),
        ("Plugins".into(), plugins::installed(&app.paths).join(", ")),
    ]
}

pub fn debug(app: &mut App, ctx: &egui::Context) -> bool {
    window(app, ctx, "debug", t!("debug.title"), 520.0, |app, ui| {
        let rows = debug_rows(app, ctx);
        table(ui, "debug", &rows);
        footer(ui, |ui| {
            if primary(ui, app, Action::Copy.label(), true) {
                let text: Vec<String> = rows.iter().map(|(a, b)| format!("{a}: {b}")).collect();
                app.copy_text(text.join("\n"));
            }
        });
        true
    })
}

pub fn about(app: &mut App, ctx: &egui::Context) -> bool {
    window(app, ctx, "about", Action::About.label(), 380.0, |_, ui| {
        ui.vertical_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
            logo::paint(ui.painter(), rect);
            ui.add_space(8.0);
            ui.label(RichText::new("BytePad").size(24.0).strong());
            muted(ui, env!("CARGO_PKG_VERSION"));
            ui.add_space(8.0);
            ui.label(t!("about.tagline"));
            ui.add_space(4.0);
            muted(ui, t!("about.fonts"));
        });
        true
    })
}
