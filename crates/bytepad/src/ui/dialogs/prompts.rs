use super::{footer, primary, secondary, window};
use crate::app::App;
use crate::ui::widgets::{Pass, draw_all, has_text_area, values};
use bytepad_i18n::t;
use eframe::egui;

pub fn show(app: &mut App, ctx: &egui::Context) {
    unsaved(app, ctx);
    changed_file(app, ctx);
    lossy(app, ctx);
    replace_everywhere(app, ctx);
    install_plugin(app, ctx);
    plugin_dialog(app, ctx);
}

fn unsaved(app: &mut App, ctx: &egui::Context) {
    let Some(id) = app.closing.asking else { return };
    let name = app.docs.get(&id).map(|d| d.doc.title.clone()).unwrap_or_default();
    let keep = window(app, ctx, "unsaved", t!("prompt.unsaved_title"), 420.0, |app, ui| {
        ui.label(t!("prompt.unsaved", file = name));
        footer(ui, |ui| {
            if primary(ui, app, t!("prompt.save"), true) {
                if app.save(id) {
                    app.continue_closing();
                } else {
                    app.closing.asking = None;
                }
            }
            if secondary(ui, t!("prompt.cancel")) {
                app.cancel_closing();
            }
            if secondary(ui, t!("prompt.dont_save")) {
                app.discard_and_continue(id);
            }
        });
        true
    });
    if !keep {
        app.cancel_closing();
    }
}

fn changed_file(app: &mut App, ctx: &egui::Context) {
    let Some(id) = app.dialogs.changed_files.first().copied() else {
        return;
    };
    let Some(open) = app.docs.get(&id) else {
        app.dialogs.changed_files.remove(0);
        return;
    };
    let name = open.doc.title.clone();
    let modified = open.doc.is_modified();
    let keep = window(app, ctx, "changed", t!("prompt.changed_title"), 440.0, |app, ui| {
        ui.label(t!("prompt.changed", file = name));
        if modified {
            ui.colored_label(app.theme.warning, t!("prompt.changed_loss"));
        }
        let mut keep = true;
        footer(ui, |ui| {
            if primary(ui, app, t!("prompt.reload"), true) {
                app.reload(id, None);
                keep = false;
            }
            if secondary(ui, t!("prompt.keep")) {
                if let Some(open) = app.docs.get_mut(&id) {
                    open.doc.mark_unsaved();
                }
                keep = false;
            }
        });
        keep
    });
    if !keep {
        app.dialogs.changed_files.retain(|c| *c != id);
    }
}

fn lossy(app: &mut App, ctx: &egui::Context) {
    let Some((id, path, count)) = app.dialogs.lossy_save.clone() else {
        return;
    };
    let encoding = app.docs.get(&id).map_or("", |d| d.doc.encoding.label);
    let keep = window(app, ctx, "lossy", t!("prompt.lossy_title"), 460.0, |app, ui| {
        ui.label(t!("prompt.lossy", count = count, encoding = encoding));
        let mut keep = true;
        footer(ui, |ui| {
            if primary(ui, app, t!("prompt.save_utf8"), true) {
                if let Some(open) = app.docs.get_mut(&id) {
                    open.doc.encoding = &bytepad_core::encoding::UTF_8;
                }
                app.save_to(id, path.clone());
                app.continue_closing();
                keep = false;
            }
            if secondary(ui, t!("prompt.save_anyway")) {
                if let Some(bytes) = app.docs.get(&id).map(|d| d.doc.encode_lossy()) {
                    app.write_document(id, path.clone(), &bytes);
                    app.continue_closing();
                }
                keep = false;
            }
            if secondary(ui, t!("prompt.cancel")) {
                app.cancel_closing();
                keep = false;
            }
        });
        keep
    });
    if !keep {
        app.dialogs.lossy_save = None;
    }
}

fn replace_everywhere(app: &mut App, ctx: &egui::Context) {
    let files = app.dialogs.confirm_file_replace;
    if !files && !app.dialogs.confirm_open_replace {
        return;
    }
    let message = if files {
        t!("prompt.replace_files", folder = app.find.directory)
    } else {
        t!("prompt.replace_open").to_owned()
    };
    let keep = window(app, ctx, "replace_all", t!("prompt.replace_title"), 460.0, |app, ui| {
        ui.label(message);
        let mut keep = true;
        footer(ui, |ui| {
            if primary(ui, app, t!("find.replace_all"), true) {
                if files {
                    app.find_in_files(true);
                } else {
                    app.replace_all_open();
                }
                keep = false;
            }
            keep &= !secondary(ui, t!("prompt.cancel"));
        });
        keep
    });
    if !keep {
        app.dialogs.confirm_file_replace = false;
        app.dialogs.confirm_open_replace = false;
    }
}

pub fn trash(app: &mut App, ctx: &egui::Context) -> bool {
    let Some(open) = app.current() else {
        return false;
    };
    let id = open.doc.id();
    let name = open.doc.title.clone();
    window(app, ctx, "trash", t!("prompt.trash_title"), 420.0, |app, ui| {
        ui.label(t!("prompt.trash", file = name));
        let mut keep = true;
        footer(ui, |ui| {
            if primary(ui, app, t!("prompt.trash_confirm"), true) {
                app.trash(id);
                keep = false;
            }
            keep &= !secondary(ui, t!("prompt.cancel"));
        });
        keep
    })
}

pub fn save_all(app: &mut App, ctx: &egui::Context) -> bool {
    window(
        app,
        ctx,
        "save_all",
        crate::command::Action::SaveAll.label(),
        420.0,
        |app, ui| {
            ui.label(t!("prompt.save_all"));
            let mut keep = true;
            footer(ui, |ui| {
                if primary(ui, app, t!("prompt.save"), true) {
                    app.save_all();
                    keep = false;
                }
                keep &= !secondary(ui, t!("prompt.cancel"));
            });
            keep
        },
    )
}

fn install_plugin(app: &mut App, ctx: &egui::Context) {
    let Some((path, manifest)) = app.dialogs.install_plugin.clone() else {
        return;
    };
    let keep = window(
        app,
        ctx,
        "install_plugin",
        t!("plugin.install_title"),
        460.0,
        |app, ui| {
            ui.label(t!(
                "plugin.install_question",
                name = manifest.name,
                version = manifest.version
            ));
            if !manifest.description.is_empty() {
                super::super::muted(ui, manifest.description.as_str());
            }
            ui.add_space(8.0);
            if manifest.permissions.is_empty() {
                ui.label(t!("plugin.no_permissions"));
            } else {
                ui.colored_label(app.theme.warning, t!("plugin.permissions"));
                for permission in &manifest.permissions {
                    ui.label(format!("• {}", crate::plugins::permission_label(*permission)));
                }
            }
            let mut keep = true;
            footer(ui, |ui| {
                if primary(ui, app, t!("plugin.confirm"), true) {
                    app.install_plugin(&path);
                    keep = false;
                }
                keep &= !secondary(ui, t!("prompt.cancel"));
            });
            keep
        },
    );
    if !keep {
        app.dialogs.install_plugin = None;
    }
}

fn plugin_dialog(app: &mut App, ctx: &egui::Context) {
    let Some(mut dialog) = app.dialogs.plugin.take() else {
        return;
    };
    let title = bytepad_i18n::arrange(&dialog.title).into_owned();
    let mut confirmed = false;
    let keep = window(app, ctx, "plugin_dialog", &title, 520.0, |app, ui| {
        let theme = app.theme.clone();
        let room = ctx.content_rect().height() - 190.0;
        egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 7.0;
            let mut pass = Pass {
                live: false,
                focus: dialog.fresh,
            };
            draw_all(ui, &theme, &mut dialog.widgets, &mut pass);
        });
        let enter = !has_text_area(&dialog.widgets) && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut keep = true;
        footer(ui, |ui| {
            confirmed = primary(ui, app, &bytepad_i18n::arrange(&dialog.confirm), true) || enter && !dialog.fresh;
            keep = !secondary(ui, t!("prompt.cancel"));
        });
        keep
    });
    if confirmed {
        let values = values(&dialog.widgets);
        app.focus_editor = true;
        app.send_to_plugin(
            &dialog.plugin,
            bytepad_plugin::Event::Dialog {
                dialog: dialog.id,
                values,
            },
        );
    } else if keep {
        dialog.fresh = false;
        app.dialogs.plugin = Some(dialog);
    }
}
