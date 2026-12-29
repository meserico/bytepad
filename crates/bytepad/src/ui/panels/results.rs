use super::{
    super::icons::{Icon, IconButton},
    Row,
};
use crate::app::{App, files::file_name, search::Source};
use bytepad_i18n::t;
use eframe::egui::{
    self, Align, Color32, FontId, Layout, Margin, Panel, ScrollArea, Sense, TextFormat, Ui,
    text::LayoutJob, vec2,
};

pub fn show(app: &mut App, ui: &mut Ui) {
    if !app.results.visible {
        return;
    }
    let frame = egui::Frame::new()
        .fill(app.theme.surface)
        .inner_margin(Margin {
            left: 10,
            right: 8,
            top: 4,
            bottom: 6,
        });
    Panel::bottom("results")
        .default_size(220.0)
        .size_range(90.0..=700.0)
        .resizable(true)
        .frame(frame)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 1.0);
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 30.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    super::super::heading(ui, t!("results.title"));
                    let summary = t!(
                        "results.summary",
                        text = app.results.query,
                        count = app.results.total,
                        files = app.results.files.len()
                    );
                    super::super::muted(ui, summary);
                    if app.results.running {
                        ui.add(egui::Spinner::new().size(14.0));
                        if ui.button(t!("results.stop")).clicked() {
                            app.results.stop();
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if IconButton::new(Icon::Close, t!("window.close"))
                            .size(26.0)
                            .show(ui)
                            .clicked()
                        {
                            app.results.visible = false;
                        }
                        if IconButton::new(Icon::Trash, t!("results.clear"))
                            .size(26.0)
                            .show(ui)
                            .clicked()
                        {
                            app.results.clear();
                        }
                        if IconButton::new(Icon::Copy, t!("results.copy"))
                            .size(26.0)
                            .show(ui)
                            .clicked()
                        {
                            let lines: Vec<String> = app
                                .results
                                .files
                                .iter()
                                .flat_map(|f| f.hits.iter().map(|h| h.text.clone()))
                                .collect();
                            app.copy_text(lines.join("\n"));
                        }
                    });
                },
            );
            list(app, ui);
        });
}

fn list(app: &mut App, ui: &mut Ui) {
    let mut rows: Vec<(usize, Option<usize>)> = Vec::new();
    for (index, file) in app.results.files.iter().enumerate() {
        rows.push((index, None));
        if !app.results.collapsed.contains(&index) {
            rows.extend((0..file.hits.len()).map(|hit| (index, Some(hit))));
        }
    }
    let mut chosen = None;
    let mut toggled = None;
    ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, 25.0, rows.len(), |ui, range| {
            for (file, hit) in &rows[range] {
                let entry = &app.results.files[*file];
                match hit {
                    None => {
                        let (name, detail) = match &entry.source {
                            Source::File(path) => (file_name(path), path.display().to_string()),
                            Source::Document(_, title) => (title.clone(), String::new()),
                        };
                        let count: usize = entry.hits.iter().map(|h| h.ranges.len()).sum();
                        let row = Row {
                            depth: 0,
                            icon: Some((Icon::File, app.theme.accent)),
                            arrow: Some(!app.results.collapsed.contains(file)),
                            text: &format!("{name} ({count})"),
                            detail: &detail,
                            selected: false,
                        };
                        if row.show(app, ui).clicked() {
                            toggled = Some(*file);
                        }
                    }
                    Some(hit) => {
                        if hit_row(app, ui, *file, *hit) {
                            chosen = Some((*file, *hit));
                        }
                    }
                }
            }
        });
    if let Some(file) = toggled
        && !app.results.collapsed.remove(&file)
    {
        app.results.collapsed.insert(file);
    }
    if let Some(at) = chosen {
        app.open_result(at);
    }
}

fn hit_row(app: &App, ui: &mut Ui, file: usize, index: usize) -> bool {
    let hit = &app.results.files[file].hits[index];
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, hit.text.as_str()));
    if app.results.selected == Some((file, index)) {
        ui.painter()
            .rect_filled(rect, 6.0, app.theme.accent.gamma_multiply(0.18));
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 6.0, app.theme.hover());
    }
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let font = FontId::monospace(12.5);
    painter.text(
        rect.left_center() + vec2(64.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        hit.line + 1,
        font.clone(),
        app.theme.muted,
    );
    let mut job = LayoutJob::default();
    let mut add = |text: &str, background: Color32| {
        let text: String = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        job.append(
            &text,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: app.theme.text,
                background,
                ..Default::default()
            },
        );
    };
    let first = hit.ranges.first().map_or(0, |r| r.start);
    let trimmed = hit.text.len() - hit.text.trim_start().len();
    let mut at = trimmed.min(first);
    for range in hit.ranges.iter().take(50) {
        let (Some(before), Some(found)) =
            (hit.text.get(at..range.start), hit.text.get(range.clone()))
        else {
            break;
        };
        add(before, Color32::TRANSPARENT);
        add(found, app.theme.warning.gamma_multiply(0.38));
        at = range.end;
    }
    add(hit.text.get(at..).unwrap_or_default(), Color32::TRANSPARENT);
    let galley = painter.layout_job(job);
    painter.galley(
        egui::pos2(rect.left() + 76.0, rect.center().y - galley.size().y / 2.0),
        galley,
        app.theme.text,
    );
    response.clicked()
}
