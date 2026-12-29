pub mod browse;
pub mod lists;
pub mod map;
pub mod results;

use super::{
    icons::{Icon, IconButton},
    theme,
};
use crate::{
    app::App,
    settings::{Panel as Kind, ProjectNode},
};
use bytepad_core::document::DocumentId;
use bytepad_i18n::t;
use bytepad_syntax::Symbol;
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Layout, Margin, Panel, Rect, Response, Sense, Ui,
    Vec2, vec2,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

#[derive(Default)]
pub struct Panels {
    pub expanded: HashSet<PathBuf>,
    pub listings: HashMap<PathBuf, Vec<(PathBuf, bool)>>,
    pub filter: String,
    pub symbols: Option<(DocumentId, u64, String, Vec<Symbol>)>,
    pub sort_symbols: bool,
    pub project_target: Vec<usize>,
    pub open_groups: HashSet<Vec<usize>>,
    pub renaming: Option<(Vec<usize>, String)>,
}

impl Panels {
    pub fn add_project_files(&mut self, projects: &mut Vec<ProjectNode>, paths: Vec<PathBuf>) {
        let target = browse::children_at(projects, &self.project_target);
        for path in paths {
            let node = ProjectNode::File(path);
            if !target.contains(&node) {
                target.push(node);
            }
        }
        self.open_groups.insert(self.project_target.clone());
    }
}

fn describe(kind: Kind) -> (Icon, &'static str) {
    match kind {
        Kind::Workspace => (Icon::Folder, t!("panel.workspace")),
        Kind::Project => (Icon::Project, t!("panel.project")),
        Kind::DocumentList => (Icon::List, t!("panel.documents")),
        Kind::FunctionList => (Icon::Function, t!("panel.functions")),
        Kind::Clipboard => (Icon::Clipboard, t!("panel.clipboard")),
        Kind::Characters => (Icon::Character, t!("panel.characters")),
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if app.distraction_free {
        return;
    }
    results::show(app, ui);
    let Some(kind) = app.settings.panel else {
        return;
    };
    let frame = egui::Frame::new()
        .fill(app.theme.surface)
        .inner_margin(Margin {
            left: 8,
            right: 6,
            top: 0,
            bottom: 6,
        });
    let response = Panel::left("side")
        .default_size(app.settings.panel_width)
        .size_range(180.0..=640.0)
        .resizable(true)
        .show_separator_line(true)
        .frame(frame)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
            header(app, ui, kind);
            match kind {
                Kind::Workspace => browse::workspace(app, ui),
                Kind::Project => browse::project(app, ui),
                Kind::DocumentList => lists::documents(app, ui),
                Kind::FunctionList => lists::functions(app, ui),
                Kind::Clipboard => lists::clipboard(app, ui),
                Kind::Characters => lists::characters(app, ui),
            }
        });
    app.settings.panel_width = response.response.rect.width().round();
}

fn header(app: &mut App, ui: &mut Ui, current: Kind) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), theme::TAB_HEIGHT),
        Layout::left_to_right(Align::Center),
        |ui| {
            for kind in Kind::ALL {
                let (icon, label) = describe(kind);
                if IconButton::new(icon, label)
                    .selected(kind == current)
                    .size(27.0)
                    .show(ui)
                    .clicked()
                {
                    app.settings.panel = Some(kind);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if IconButton::new(Icon::Close, t!("window.close"))
                    .size(24.0)
                    .show(ui)
                    .clicked()
                {
                    app.settings.panel = None;
                }
            });
        },
    );
    ui.add_space(2.0);
    super::heading(ui, describe(current).1);
    ui.add_space(4.0);
}

pub struct Row<'a> {
    pub depth: usize,
    pub icon: Option<(Icon, Color32)>,
    pub arrow: Option<bool>,
    pub text: &'a str,
    pub detail: &'a str,
    pub selected: bool,
}

impl Row<'_> {
    pub fn show(self, app: &App, ui: &mut Ui) -> Response {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, self.selected, self.text)
        });
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        if self.selected {
            painter.rect_filled(
                rect,
                CornerRadius::same(theme::RADIUS_SMALL),
                app.theme.accent.gamma_multiply(0.18),
            );
        } else if response.hovered() {
            painter.rect_filled(
                rect,
                CornerRadius::same(theme::RADIUS_SMALL),
                app.theme.hover(),
            );
        }
        let mut x = rect.left() + 4.0 + self.depth as f32 * 14.0;
        let mut place = |width: f32| {
            let area = Rect::from_min_size(egui::pos2(x, rect.top()), vec2(width, rect.height()));
            x += width;
            area
        };
        if let Some(open) = self.arrow {
            let icon = if open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            };
            let area = place(16.0);
            icon.paint(
                &painter,
                Rect::from_center_size(area.center(), Vec2::splat(13.0)),
                app.theme.muted,
            );
        }
        if let Some((icon, color)) = self.icon {
            let area = place(20.0);
            icon.paint(
                &painter,
                Rect::from_center_size(area.center(), Vec2::splat(15.0)),
                color,
            );
        }
        let label = painter.layout_no_wrap(
            self.text.to_owned(),
            FontId::proportional(13.0),
            app.theme.text,
        );
        let area = place(label.size().x + 8.0);
        painter.galley(
            egui::pos2(area.left() + 2.0, rect.center().y - label.size().y / 2.0),
            label,
            app.theme.text,
        );
        if !self.detail.is_empty() {
            let detail = painter.layout_no_wrap(
                self.detail.to_owned(),
                FontId::proportional(11.5),
                app.theme.muted,
            );
            let area = place(detail.size().x);
            painter.galley(
                egui::pos2(area.left(), rect.center().y - detail.size().y / 2.0),
                detail,
                app.theme.muted,
            );
        }
        response
    }
}

pub fn filter_box(app: &mut App, ui: &mut Ui) {
    ui.add(
        egui::TextEdit::singleline(&mut app.panels.filter)
            .hint_text(t!("panel.filter"))
            .desired_width(f32::INFINITY)
            .margin(vec2(8.0, 5.0)),
    );
    ui.add_space(4.0);
}
