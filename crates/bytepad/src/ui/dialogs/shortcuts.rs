use super::{
    super::icons::{Icon, IconButton},
    footer, secondary, window,
};
use crate::{
    app::App,
    command::{Action, Command},
    shortcut::Shortcut,
};
use bytepad_i18n::t;
use eframe::egui::{self, Event, Key, RichText, ScrollArea, TextEdit, Ui, vec2};

#[derive(Default)]
pub struct State {
    filter: String,
    capturing: Option<Command>,
    conflict: Option<String>,
}

fn assign(app: &mut App, command: &Command, shortcut: Option<Shortcut>) {
    match command {
        Command::Action(action) => {
            if shortcut == action.default_shortcut() {
                app.settings.shortcuts.remove(action.id());
            } else {
                app.settings.shortcuts.insert(action.id().into(), shortcut);
            }
        }
        Command::RunMacro(name) => {
            if let Some(saved) = app.automation.macros.get_mut(name) {
                saved.shortcut = shortcut;
            }
            app.store_automation();
        }
        Command::RunSaved(name) => {
            if let Some(saved) = app.automation.runs.get_mut(name) {
                saved.shortcut = shortcut;
            }
            app.store_automation();
        }
        _ => {}
    }
    app.rebuild_shortcuts();
}

fn describe(command: &Command) -> String {
    match command {
        Command::Action(action) => format!("{}: {}", action.group().label(), action.label()),
        Command::RunMacro(name) => format!("{}: {name}", t!("menu.macro")),
        Command::RunSaved(name) => format!("{}: {name}", t!("menu.run")),
        _ => String::new(),
    }
}

fn capture(app: &mut App, ui: &Ui, command: &Command) {
    let pressed = ui.input_mut(|i| {
        let found = i.events.iter().find_map(|e| match e {
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => Some((*modifiers, *key)),
            Event::Copy => Some((egui::Modifiers::COMMAND, Key::C)),
            Event::Cut => Some((egui::Modifiers::COMMAND, Key::X)),
            Event::Paste(_) => Some((egui::Modifiers::COMMAND, Key::V)),
            _ => None,
        });
        if found.is_some() {
            i.events.clear();
        }
        found
    });
    let Some((modifiers, key)) = pressed else {
        return;
    };
    app.dialogs.shortcuts.capturing = None;
    if key == Key::Escape && modifiers.is_none() {
        return;
    }
    let shortcut = Shortcut::from_event(modifiers, key);
    let printable = modifiers.is_none() || modifiers.shift_only();
    if printable && key.name().chars().count() == 1 {
        app.dialogs.shortcuts.conflict = Some(t!("shortcuts.needs_modifier").into());
        return;
    }
    let other = app
        .shortcuts
        .get(&shortcut)
        .filter(|c| *c != command)
        .cloned();
    app.dialogs.shortcuts.conflict = other
        .as_ref()
        .map(|o| t!("shortcuts.replaced", command = describe(o)));
    if let Some(other) = other {
        assign(app, &other, None);
    }
    assign(app, command, Some(shortcut));
}

pub fn show(app: &mut App, ctx: &egui::Context) -> bool {
    window(
        app,
        ctx,
        "shortcuts",
        t!("shortcuts.title"),
        640.0,
        |app, ui| {
            if let Some(command) = app.dialogs.shortcuts.capturing.clone() {
                capture(app, ui, &command);
            }
            ui.add(
                TextEdit::singleline(&mut app.dialogs.shortcuts.filter)
                    .hint_text(t!("panel.filter"))
                    .desired_width(f32::INFINITY)
                    .margin(vec2(8.0, 6.0)),
            );
            if let Some(conflict) = &app.dialogs.shortcuts.conflict {
                ui.colored_label(app.theme.warning, conflict);
            }
            ui.add_space(4.0);
            let filter = app.dialogs.shortcuts.filter.to_lowercase();
            let actions = Action::ALL
                .iter()
                .map(|a| (Command::Action(*a), app.shortcut(*a)));
            let macros = app
                .automation
                .macros
                .iter()
                .map(|(n, m)| (Command::RunMacro(n.clone()), m.shortcut));
            let runs = app
                .automation
                .runs
                .iter()
                .map(|(n, r)| (Command::RunSaved(n.clone()), r.shortcut));
            let rows: Vec<(Command, Option<Shortcut>, String)> = actions
                .chain(macros)
                .chain(runs)
                .map(|(command, shortcut)| {
                    let label = describe(&command);
                    (command, shortcut, label)
                })
                .filter(|(_, shortcut, label)| {
                    label.to_lowercase().contains(&filter)
                        || shortcut.is_some_and(|s| s.label().to_lowercase().contains(&filter))
                })
                .collect();
            ScrollArea::vertical()
                .max_height(400.0)
                .auto_shrink([false, true])
                .show_rows(ui, 30.0, rows.len(), |ui, range| {
                    for (command, shortcut, label) in &rows[range] {
                        ui.horizontal(|ui| {
                            ui.set_height(30.0 - ui.spacing().item_spacing.y);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if IconButton::new(Icon::Close, t!("shortcuts.clear"))
                                        .size(22.0)
                                        .enabled(shortcut.is_some())
                                        .show(ui)
                                        .clicked()
                                    {
                                        assign(app, command, None);
                                    }
                                    let capturing =
                                        app.dialogs.shortcuts.capturing.as_ref() == Some(command);
                                    let text = if capturing {
                                        RichText::new(t!("shortcuts.press")).color(app.theme.accent)
                                    } else {
                                        RichText::new(shortcut.map_or("—".into(), |s| s.label()))
                                    };
                                    if ui
                                        .add(egui::Button::new(text).min_size(vec2(170.0, 24.0)))
                                        .clicked()
                                    {
                                        app.dialogs.shortcuts.capturing = Some(command.clone());
                                        app.dialogs.shortcuts.conflict = None;
                                    }
                                    ui.with_layout(
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.add(egui::Label::new(label.as_str()).truncate());
                                        },
                                    );
                                },
                            );
                        });
                    }
                });
            footer(ui, |ui| {
                if secondary(ui, t!("shortcuts.reset")) {
                    app.settings.shortcuts.clear();
                    app.rebuild_shortcuts();
                }
            });
            true
        },
    )
}
