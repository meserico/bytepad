use super::{icons::Icon, menu::icon_action};
use crate::{app::App, command::Action as A};
use eframe::egui::{self, Align, Layout, Panel, ScrollArea, Ui, vec2};

const GROUPS: &[&[(Icon, A)]] = &[
    &[
        (Icon::New, A::New),
        (Icon::Open, A::Open),
        (Icon::Save, A::Save),
        (Icon::SaveAll, A::SaveAll),
        (Icon::Print, A::Print),
    ],
    &[
        (Icon::Cut, A::Cut),
        (Icon::Copy, A::Copy),
        (Icon::Paste, A::Paste),
    ],
    &[(Icon::Undo, A::Undo), (Icon::Redo, A::Redo)],
    &[
        (Icon::Search, A::Find),
        (Icon::Replace, A::Replace),
        (Icon::Bookmark, A::ToggleBookmark),
    ],
    &[(Icon::ZoomIn, A::ZoomIn), (Icon::ZoomOut, A::ZoomOut)],
    &[
        (Icon::Wrap, A::WordWrap),
        (Icon::Symbols, A::ShowSpaces),
        (Icon::Guides, A::ShowIndentGuides),
        (Icon::Split, A::CloneToOther),
    ],
    &[
        (Icon::Folder, A::WorkspacePanel),
        (Icon::List, A::DocumentList),
        (Icon::Function, A::FunctionList),
        (Icon::Map, A::DocumentMap),
    ],
    &[
        (Icon::Record, A::MacroRecord),
        (Icon::Play, A::MacroPlay),
        (Icon::Eye, A::Monitor),
    ],
];

pub fn show(app: &mut App, ui: &mut Ui) {
    let frame = egui::Frame::new()
        .fill(app.theme.surface)
        .inner_margin(egui::Margin::symmetric(8, 0));
    Panel::top("toolbar")
        .exact_size(38.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                icon_action(app, ui, Icon::Settings, A::Preferences);
                icon_action(
                    app,
                    ui,
                    if app.theme.dark {
                        Icon::Sun
                    } else {
                        Icon::Moon
                    },
                    A::ToggleTheme,
                );
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ScrollArea::horizontal()
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (index, group) in GROUPS.iter().enumerate() {
                                if index > 0 {
                                    let (rect, _) = ui.allocate_exact_size(
                                        vec2(11.0, 30.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().vline(
                                        rect.center().x,
                                        rect.y_range().shrink(6.0),
                                        egui::Stroke::new(1.0, app.theme.border),
                                    );
                                }
                                for (icon, action) in *group {
                                    let icon = if *action == A::MacroRecord && app.recorder.active {
                                        Icon::Stop
                                    } else {
                                        *icon
                                    };
                                    icon_action(app, ui, icon, *action);
                                }
                            }
                        });
                });
            });
        });
}
