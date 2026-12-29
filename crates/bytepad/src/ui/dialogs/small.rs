use super::{footer, labelled, primary, secondary, tabs, text_field, window};
use crate::{
    app::{App, Tone},
    command::{Action, Command},
    settings::{SavedRun, Step},
    ui::panels::Row,
};
use bytepad_core::text;
use bytepad_i18n::t;
use eframe::egui::{self, DragValue, Key, ScrollArea, Ui};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum GoToMode {
    #[default]
    Line,
    Offset,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ColumnMode {
    #[default]
    Text,
    Number,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Radix {
    #[default]
    Decimal,
    Hex,
    Octal,
    Binary,
}

pub struct State {
    pub go_to: GoToMode,
    pub column: ColumnMode,
    pub start: i64,
    pub step: i64,
    pub repeat: u32,
    pub leading_zeros: bool,
    pub radix: Radix,
    pub from: u32,
    pub to: u32,
    pub times: usize,
    pub until_end: bool,
    pub chosen: Option<String>,
    pub selected: usize,
    pub name: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            go_to: GoToMode::Line,
            column: ColumnMode::Text,
            start: 1,
            step: 1,
            repeat: 1,
            leading_zeros: false,
            radix: Radix::Decimal,
            from: 128,
            to: 255,
            times: 1,
            until_end: false,
            chosen: None,
            selected: 0,
            name: String::new(),
        }
    }
}

fn entered(ui: &Ui, response: &egui::Response) -> bool {
    response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

pub fn go_to(app: &mut App, ctx: &egui::Context) -> bool {
    let focus = app.dialogs.focus;
    window(app, ctx, "go_to", t!("goto.title"), 360.0, |app, ui| {
        let mut mode = app.dialogs.small.go_to;
        tabs(
            ui,
            app,
            &mut mode,
            &[
                (GoToMode::Line, t!("goto.line")),
                (GoToMode::Offset, t!("goto.offset")),
            ],
        );
        app.dialogs.small.go_to = mode;
        let Some(open) = app.current() else {
            return false;
        };
        let id = open.doc.id();
        let head = open.doc.selections(app.focused).primary().head;
        let (current, last) = match mode {
            GoToMode::Line => (
                open.doc.caret_line(app.focused) + 1,
                open.doc.rope().len_lines(),
            ),
            GoToMode::Offset => (head, open.doc.len()),
        };
        super::super::muted(ui, t!("goto.range", current = current, last = last));
        let response = text_field(ui, &mut app.dialogs.text, focus);
        let submit = entered(ui, &response);
        let mut keep = true;
        footer(ui, |ui| {
            if primary(ui, app, t!("goto.go"), true) || submit {
                let mut parts = app
                    .dialogs
                    .text
                    .split([':', ','])
                    .map(|p| p.trim().parse::<usize>());
                if let Some(Ok(target)) = parts.next() {
                    match mode {
                        GoToMode::Line => {
                            let column = parts.next().and_then(Result::ok).unwrap_or(1);
                            app.go_to(id, target.saturating_sub(1), column.saturating_sub(1));
                        }
                        GoToMode::Offset => {
                            app.edit(|doc, pane| doc.set_caret(pane, target));
                        }
                    }
                    keep = false;
                }
            }
            keep &= !secondary(ui, t!("prompt.cancel"));
        });
        keep
    })
}

fn render_number(value: i64, radix: Radix, width: usize) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let value = value.unsigned_abs();
    let digits = match radix {
        Radix::Decimal => value.to_string(),
        Radix::Hex => format!("{value:x}"),
        Radix::Octal => format!("{value:o}"),
        Radix::Binary => format!("{value:b}"),
    };
    format!("{sign}{digits:0>width$}")
}

pub fn column_editor(app: &mut App, ctx: &egui::Context) -> bool {
    let focus = app.dialogs.focus;
    window(app, ctx, "column", t!("column.title"), 420.0, |app, ui| {
        let mut mode = app.dialogs.small.column;
        tabs(
            ui,
            app,
            &mut mode,
            &[
                (ColumnMode::Text, t!("column.text")),
                (ColumnMode::Number, t!("column.number")),
            ],
        );
        app.dialogs.small.column = mode;
        let mut submit = false;
        if mode == ColumnMode::Text {
            let response = text_field(ui, &mut app.dialogs.text, focus);
            submit = entered(ui, &response);
        } else {
            let state = &mut app.dialogs.small;
            labelled(ui, t!("column.start"), |ui| {
                ui.add(DragValue::new(&mut state.start));
            });
            labelled(ui, t!("column.step"), |ui| {
                ui.add(DragValue::new(&mut state.step));
            });
            labelled(ui, t!("column.repeat"), |ui| {
                ui.add(DragValue::new(&mut state.repeat).range(1..=1_000_000));
            });
            ui.horizontal(|ui| {
                ui.radio_value(&mut state.radix, Radix::Decimal, t!("column.decimal"));
                ui.radio_value(&mut state.radix, Radix::Hex, t!("column.hex"));
                ui.radio_value(&mut state.radix, Radix::Octal, t!("column.octal"));
                ui.radio_value(&mut state.radix, Radix::Binary, t!("column.binary"));
            });
            ui.checkbox(&mut state.leading_zeros, t!("column.zeros"));
        }
        let mut keep = true;
        footer(ui, |ui| {
            if primary(ui, app, t!("column.insert"), true) || submit {
                apply_column(app, mode);
                keep = false;
            }
            keep &= !secondary(ui, t!("prompt.cancel"));
        });
        keep
    })
}

fn apply_column(app: &mut App, mode: ColumnMode) {
    let tab_width = app.indent().width;
    let inserted = app.dialogs.text.clone();
    let State {
        start,
        step,
        repeat,
        radix,
        leading_zeros,
        ..
    } = app.dialogs.small;
    app.edit(|doc, pane| {
        if mode == ColumnMode::Text {
            return doc.column_insert(pane, tab_width, |_| inserted.clone());
        }
        let count = if doc.selections(pane).is_multiple() {
            doc.selections(pane).len()
        } else {
            doc.rope().len_lines() - doc.caret_line(pane)
        };
        let value = |index: usize| {
            start.saturating_add(step.saturating_mul((index / repeat.max(1) as usize) as i64))
        };
        let last = value(count.saturating_sub(1));
        let width = if leading_zeros {
            [start, last]
                .map(|v| render_number(v.saturating_abs(), radix, 0).len())
                .into_iter()
                .max()
                .unwrap_or(0)
        } else {
            0
        };
        doc.column_insert(pane, tab_width, |index| {
            render_number(value(index), radix, width)
        })
    });
}

pub fn find_characters(app: &mut App, ctx: &egui::Context) -> bool {
    window(
        app,
        ctx,
        "characters",
        t!("characters.title"),
        420.0,
        |app, ui| {
            let state = &mut app.dialogs.small;
            for (label, from, to) in [
                (t!("characters.ascii"), 0, 127),
                (t!("characters.non_ascii"), 128, 0x10_FFFF),
            ] {
                let active = (state.from, state.to) == (from, to);
                if ui.radio(active, label).clicked() {
                    (state.from, state.to) = (from, to);
                }
            }
            labelled(ui, t!("characters.range"), |ui| {
                ui.add(DragValue::new(&mut state.from).range(0..=0x10_FFFFu32));
                ui.label("–");
                ui.add(DragValue::new(&mut state.to).range(0..=0x10_FFFFu32));
            });
            let (from, to) = (state.from, state.to);
            let mut keep = true;
            let mut direction = None;
            footer(ui, |ui| {
                if primary(ui, app, t!("find.next"), true) {
                    direction = Some(true);
                }
                if secondary(ui, t!("find.previous")) {
                    direction = Some(false);
                }
                keep = !secondary(ui, t!("window.close"));
            });
            if let Some(forward) = direction {
                seek_character(app, from, to, forward);
            }
            keep
        },
    )
}

fn seek_character(app: &mut App, from: u32, to: u32, forward: bool) {
    let matches = move |c: char| (from..=to).contains(&(c as u32));
    let found = app.edit(|doc, pane| {
        let selection = doc.selections(pane).primary();
        let rope = doc.rope();
        let found = if forward {
            let start = selection.end();
            rope.chars_at(start)
                .position(matches)
                .map(|offset| start + offset)
        } else {
            let mut at = selection.start();
            let mut chars = rope.chars_at(at);
            loop {
                match chars.prev() {
                    Some(c) if matches(c) => break Some(at - 1),
                    Some(_) => at -= 1,
                    None => break None,
                }
            }
        };
        if let Some(at) = found {
            doc.select(pane, at, at + 1);
        }
        found.is_some()
    });
    if found == Some(false) {
        app.toast(Tone::Info, t!("characters.none"));
    }
}

pub fn rename(app: &mut App, ctx: &egui::Context) -> bool {
    let focus = app.dialogs.focus;
    window(app, ctx, "rename", t!("rename.title"), 400.0, |app, ui| {
        let response = text_field(ui, &mut app.dialogs.text, focus);
        let submit = entered(ui, &response);
        let mut keep = true;
        footer(ui, |ui| {
            if primary(ui, app, t!("rename.confirm"), true) || submit {
                if let Some(id) = app.current_id() {
                    let name = app.dialogs.text.clone();
                    app.rename(id, &name);
                }
                keep = false;
            }
            keep &= !secondary(ui, t!("prompt.cancel"));
        });
        keep
    })
}

pub fn save_macro(app: &mut App, ctx: &egui::Context) -> bool {
    let focus = app.dialogs.focus;
    window(
        app,
        ctx,
        "save_macro",
        t!("macro.save_title"),
        400.0,
        |app, ui| {
            let response = text_field(ui, &mut app.dialogs.text, focus);
            let submit = entered(ui, &response);
            let name = app.dialogs.text.trim().to_owned();
            let mut keep = true;
            footer(ui, |ui| {
                if (primary(ui, app, t!("prompt.save"), !name.is_empty()) || submit)
                    && !name.is_empty()
                {
                    app.save_macro(name.clone());
                    keep = false;
                }
                keep &= !secondary(ui, t!("prompt.cancel"));
            });
            keep
        },
    )
}

pub fn repeat_macro(app: &mut App, ctx: &egui::Context) -> bool {
    window(
        app,
        ctx,
        "repeat_macro",
        t!("macro.repeat_title"),
        420.0,
        |app, ui| {
            let names: Vec<String> = app.automation.macros.keys().cloned().collect();
            let current = t!("macro.current");
            let chosen = app.dialogs.small.chosen.clone();
            labelled(ui, t!("macro.which"), |ui| {
                egui::ComboBox::from_id_salt("macro")
                    .selected_text(chosen.as_deref().unwrap_or(current))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut app.dialogs.small.chosen, None, current);
                        for name in &names {
                            ui.selectable_value(
                                &mut app.dialogs.small.chosen,
                                Some(name.clone()),
                                name,
                            );
                        }
                    });
            });
            let state = &mut app.dialogs.small;
            labelled(ui, t!("macro.times"), |ui| {
                ui.add_enabled(
                    !state.until_end,
                    DragValue::new(&mut state.times).range(1..=100_000),
                );
            });
            ui.checkbox(&mut state.until_end, t!("macro.until_end"));
            let (times, until_end) = (state.times, state.until_end);
            let steps: Vec<Step> = match &app.dialogs.small.chosen {
                Some(name) => app
                    .automation
                    .macros
                    .get(name)
                    .map(|m| m.steps.clone())
                    .unwrap_or_default(),
                None => app.recorder.steps.clone(),
            };
            let mut keep = true;
            footer(ui, |ui| {
                if primary(ui, app, t!("macro.run"), !steps.is_empty()) {
                    if until_end {
                        app.play_to_end(ctx, &steps);
                    } else {
                        app.play(ctx, &steps, times);
                    }
                    keep = false;
                }
                keep &= !secondary(ui, t!("prompt.cancel"));
            });
            keep
        },
    )
}

pub fn run(app: &mut App, ctx: &egui::Context) -> bool {
    let focus = app.dialogs.focus;
    window(app, ctx, "run", t!("run.title"), 520.0, |app, ui| {
        let response = text_field(ui, &mut app.dialogs.text, focus);
        let submit = entered(ui, &response);
        super::super::muted(ui, t!("run.variables"));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            for name in [
                "file", "dir", "name", "stem", "ext", "word", "line", "column",
            ] {
                let variable = format!("${{{name}}}");
                if ui
                    .small_button(&variable)
                    .on_hover_text(app.expand_variables(&variable))
                    .clicked()
                {
                    app.dialogs.text.push_str(&variable);
                }
            }
        });
        ui.add_space(6.0);
        labelled(ui, t!("run.name"), |ui| {
            text_field(ui, &mut app.dialogs.small.name, false);
        });
        let command = app.dialogs.text.trim().to_owned();
        let name = app.dialogs.small.name.trim().to_owned();
        let mut keep = true;
        footer(ui, |ui| {
            if (primary(ui, app, t!("run.run"), !command.is_empty()) || submit)
                && !command.is_empty()
            {
                app.launch(&command);
                keep = false;
            }
            let ready = !command.is_empty() && !name.is_empty();
            if ui
                .add_enabled(
                    ready,
                    egui::Button::new(t!("prompt.save")).min_size(egui::vec2(80.0, 30.0)),
                )
                .clicked()
            {
                app.automation.runs.insert(
                    name.clone(),
                    SavedRun {
                        command: command.clone(),
                        shortcut: None,
                    },
                );
                app.store_automation();
            }
            keep &= !secondary(ui, t!("prompt.cancel"));
        });
        keep
    })
}

pub fn palette(app: &mut App, ctx: &egui::Context) -> bool {
    let focus = app.dialogs.focus;
    window(
        app,
        ctx,
        "palette",
        t!("palette.title"),
        560.0,
        |app, ui| {
            let (up, down, enter) = ui.input_mut(|i| {
                let none = egui::Modifiers::NONE;
                (
                    i.consume_key(none, Key::ArrowUp),
                    i.consume_key(none, Key::ArrowDown),
                    i.key_pressed(Key::Enter),
                )
            });
            let response = text_field(ui, &mut app.dialogs.text, focus);
            if response.changed() {
                app.dialogs.small.selected = 0;
            }
            let wanted: Vec<String> = app
                .dialogs
                .text
                .to_lowercase()
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            let mut entries: Vec<(String, String, Command)> = Action::ALL
                .iter()
                .filter(|a| app.is_enabled(**a) && **a != Action::CommandPalette)
                .map(|a| {
                    let hint = app.shortcut(*a).map(|s| s.label()).unwrap_or_default();
                    (
                        format!("{}: {}", a.group().label(), a.label().trim_end_matches('…')),
                        hint,
                        Command::Action(*a),
                    )
                })
                .collect();
            if !wanted.is_empty() {
                let language = crate::command::Group::Language.label();
                entries.extend(app.registry.ids().into_iter().map(|l| {
                    (
                        format!("{language}: {}", l.name),
                        String::new(),
                        Command::SetLanguage(l.id),
                    )
                }));
            }
            entries.retain(|(label, _, _)| {
                let label = label.to_lowercase();
                wanted.iter().all(|w| label.contains(w.as_str()))
            });
            let count = entries.len().max(1);
            let selected = &mut app.dialogs.small.selected;
            if down {
                *selected = (*selected + 1) % count;
            }
            if up {
                *selected = (*selected + count - 1) % count;
            }
            let selected = *selected;
            let mut chosen = (enter && !entries.is_empty()).then_some(selected);
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut area = ScrollArea::vertical()
                .max_height(360.0)
                .auto_shrink([false, true]);
            if up || down || response.changed() {
                area = area.vertical_scroll_offset((selected as f32 - 6.0).max(0.0) * 25.0);
            }
            area.show_rows(ui, 25.0, entries.len(), |ui, range| {
                for index in range {
                    let (label, hint, _) = &entries[index];
                    let row = Row {
                        depth: 0,
                        icon: None,
                        arrow: None,
                        text: label,
                        detail: hint,
                        selected: index == selected,
                    };
                    if row.show(app, ui).clicked() {
                        chosen = Some(index);
                    }
                }
            });
            let Some((_, _, command)) = chosen.and_then(|i| entries.into_iter().nth(i)) else {
                return true;
            };
            app.dialogs.current = None;
            app.focus_editor = true;
            app.run(ctx, command);
            false
        },
    )
}

pub fn word_count(content: &str) -> usize {
    content
        .split(|c: char| text::classify(c, "'") != text::CharClass::Word)
        .filter(|w| !w.is_empty())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_every_radix() {
        assert_eq!(render_number(-5, Radix::Decimal, 3), "-005");
        assert_eq!(render_number(255, Radix::Hex, 0), "ff");
        assert_eq!(render_number(5, Radix::Binary, 4), "0101");
    }

    #[test]
    fn counts_words() {
        assert_eq!(word_count("don't stop — naïve_1!"), 3);
    }
}
