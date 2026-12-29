pub mod find;
pub mod info;
pub mod languages;
pub mod plugins;
pub mod preferences;
pub mod prompts;
pub mod shortcuts;
pub mod small;
pub mod styles;

use super::{
    icons::{Icon, IconButton},
    theme,
};
use crate::app::App;
use bytepad_core::document::DocumentId;
use bytepad_i18n::t;
use eframe::egui::{self, Align, Align2, Button, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Ui, vec2};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dialog {
    GoTo,
    ColumnEditor,
    FindCharacters,
    Palette,
    Summary,
    Languages,
    Preferences,
    Styles,
    Shortcuts,
    SaveMacro,
    RepeatMacro,
    Run,
    Plugins,
    CommandLine,
    DebugInfo,
    About,
    Rename,
    ConfirmTrash,
    ConfirmSaveAll,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FindTab {
    Find,
    Replace,
    Files,
    Mark,
}

#[derive(Default)]
pub struct Dialogs {
    pub current: Option<Dialog>,
    pub find: Option<FindTab>,
    pub lossy_save: Option<(DocumentId, PathBuf, usize)>,
    pub changed_files: Vec<DocumentId>,
    pub text: String,
    pub focus: bool,
    pub small: small::State,
    pub styles: styles::State,
    pub shortcuts: shortcuts::State,
    pub languages: languages::State,
    pub preferences: preferences::State,
    pub plugin: Option<crate::plugins::PluginDialog>,
    pub install_plugin: Option<(PathBuf, bytepad_plugin_runtime::Manifest)>,
    pub confirm_open_replace: bool,
    pub confirm_file_replace: bool,
    modal: bool,
}

impl Dialogs {
    pub fn open(&mut self, dialog: Dialog) {
        self.current = Some(dialog);
        self.focus = true;
        self.text.clear();
        self.small = small::State::default();
    }

    pub fn open_rename(&mut self, name: Option<String>) {
        self.open(Dialog::Rename);
        self.text = name.unwrap_or_default();
    }

    pub fn captures_keys(&self) -> bool {
        self.modal
            || self.current.is_some()
            || self.plugin.is_some()
            || self.install_plugin.is_some()
            || self.lossy_save.is_some()
            || !self.changed_files.is_empty()
            || self.confirm_file_replace
            || self.confirm_open_replace
    }
}

const SETTLING_PASSES: u8 = 3;

#[derive(Clone, Copy)]
struct Placement {
    screen: egui::Rect,
    size: egui::Vec2,
    pass: u64,
    settling: u8,
}

fn placement(ctx: &egui::Context, id: egui::Id, width: f32, modal: bool) -> Option<egui::Pos2> {
    let screen = ctx.content_rect();
    let pass = ctx.cumulative_pass_nr();
    let key = id.with("placement");
    let previous = ctx.data(|data| data.get_temp::<Placement>(key));
    let size = egui::AreaState::load(ctx, id)
        .and_then(|area| area.size)
        .unwrap_or(vec2(width + 40.0, screen.height() * 0.5));
    let settling = match previous {
        Some(last) if last.screen == screen && (!modal || pass <= last.pass + 1) => {
            if last.settling > 0 && last.size != size {
                SETTLING_PASSES
            } else {
                last.settling
            }
        }
        _ => SETTLING_PASSES,
    };
    let next = Placement {
        screen,
        size,
        pass,
        settling: settling.saturating_sub(1),
    };
    ctx.data_mut(|data| data.insert_temp(key, next));
    if settling == 0 {
        return None;
    }
    ctx.request_repaint();
    let top = if modal {
        (screen.height() - size.y) / 2.0
    } else {
        (screen.height() * 0.12).max(48.0)
    };
    Some(screen.min + vec2((screen.width() - size.x) / 2.0, top.max(0.0)).round())
}

pub fn window(
    app: &mut App,
    ctx: &egui::Context,
    id: &str,
    title: &str,
    width: f32,
    contents: impl FnOnce(&mut App, &mut Ui) -> bool,
) -> bool {
    let theme = app.theme.clone();
    let frame = Frame::new()
        .fill(theme.raised)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(CornerRadius::same(theme::WINDOW_RADIUS))
        .shadow(ctx.global_style().visuals.window_shadow)
        .inner_margin(Margin {
            left: 20,
            right: 20,
            top: 12,
            bottom: 18,
        });
    let screen = ctx.content_rect();
    let mut keep = true;
    let id = egui::Id::unique(id);
    let mut window = egui::Window::new(title)
        .id(id)
        .order(egui::Order::Foreground)
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .frame(frame)
        .constrain(true);
    if let Some(position) = placement(ctx, id, width, id != egui::Id::unique(find::WINDOW)) {
        window = window.current_pos(position);
    }
    window.show(ctx, |ui| {
        ui.set_width(width.min(screen.width() - 60.0));
        ui.set_max_height(screen.height() - 90.0);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 30.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                if IconButton::new(Icon::Close, t!("window.close"))
                    .size(26.0)
                    .show(ui)
                    .clicked()
                {
                    keep = false;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.label(RichText::new(title).size(16.0).strong());
                });
            },
        );
        ui.add_space(6.0);
        keep &= contents(app, ui);
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.any_popup_open() {
        keep = false;
    }
    if !keep {
        app.focus_editor = true;
    }
    keep
}

pub fn primary(ui: &mut Ui, app: &App, label: &str, enabled: bool) -> bool {
    let button = Button::new(RichText::new(label).color(app.theme.on_accent).strong())
        .fill(app.theme.accent)
        .stroke(Stroke::NONE)
        .min_size(vec2(88.0, 30.0));
    ui.add_enabled(enabled, button).clicked()
}

pub fn secondary(ui: &mut Ui, label: &str) -> bool {
    ui.add(Button::new(label).min_size(vec2(80.0, 30.0))).clicked()
}

pub fn footer(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    ui.add_space(12.0);
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 32.0),
        Layout::right_to_left(Align::Center),
        contents,
    );
}

pub fn labelled(ui: &mut Ui, label: &str, contents: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let width = (ui.available_width() * 0.36).min(210.0);
        ui.allocate_ui_with_layout(vec2(width, 28.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(width);
            ui.add(egui::Label::new(label).wrap());
        });
        contents(ui);
    });
}

pub fn text_field(ui: &mut Ui, text: &mut String, focus: bool) -> egui::Response {
    let response = ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(ui.available_width())
            .margin(vec2(8.0, 6.0)),
    );
    if focus {
        response.request_focus();
    }
    response
}

pub fn tabs<T: Copy + PartialEq>(ui: &mut Ui, app: &App, current: &mut T, options: &[(T, &str)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (value, label) in options {
            let active = *current == *value;
            let text = RichText::new(*label).color(if active { app.theme.accent } else { app.theme.muted });
            let fill = if active {
                app.theme.accent.gamma_multiply(0.16)
            } else {
                egui::Color32::TRANSPARENT
            };
            let button = Button::new(text)
                .fill(fill)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(theme::RADIUS));
            if ui.add(button).clicked() {
                *current = *value;
            }
        }
    });
    ui.add_space(8.0);
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    app.dialogs.modal = app.closing.asking.is_some();
    if app.dialogs.captures_keys() {
        backdrop(ctx);
    }
    find::show(app, ctx);
    if let Some(dialog) = app.dialogs.current {
        let keep = match dialog {
            Dialog::GoTo => small::go_to(app, ctx),
            Dialog::ColumnEditor => small::column_editor(app, ctx),
            Dialog::FindCharacters => small::find_characters(app, ctx),
            Dialog::SaveMacro => small::save_macro(app, ctx),
            Dialog::RepeatMacro => small::repeat_macro(app, ctx),
            Dialog::Run => small::run(app, ctx),
            Dialog::Rename => small::rename(app, ctx),
            Dialog::Palette => small::palette(app, ctx),
            Dialog::Summary => info::summary(app, ctx),
            Dialog::Plugins => plugins::show(app, ctx),
            Dialog::CommandLine => info::command_line(app, ctx),
            Dialog::DebugInfo => info::debug(app, ctx),
            Dialog::About => info::about(app, ctx),
            Dialog::Preferences => preferences::show(app, ctx),
            Dialog::Styles => styles::show(app, ctx),
            Dialog::Shortcuts => shortcuts::show(app, ctx),
            Dialog::Languages => languages::show(app, ctx),
            Dialog::ConfirmTrash => prompts::trash(app, ctx),
            Dialog::ConfirmSaveAll => prompts::save_all(app, ctx),
        };
        app.dialogs.focus = false;
        if !keep && app.dialogs.current == Some(dialog) {
            app.dialogs.current = None;
        }
    }
    prompts::show(app, ctx);
}

fn backdrop(ctx: &egui::Context) {
    let rect = ctx.content_rect();
    egui::Area::new(egui::Id::unique("backdrop"))
        .order(egui::Order::Middle)
        .anchor(Align2::LEFT_TOP, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            let (area, _) = ui.allocate_exact_size(rect.size(), egui::Sense::click_and_drag());
            let radius = CornerRadius::same(super::window::radius(ctx));
            ui.painter()
                .rect_filled(area, radius, egui::Color32::from_black_alpha(70));
        });
}
