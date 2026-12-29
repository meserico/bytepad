use super::theme::{self, Theme};
use bytepad_i18n::arrange;
use bytepad_plugin::{TreeNode, Value, Widget};
use eframe::egui::{
    self, Align2, Button, ComboBox, CornerRadius, FontFamily, FontId, Rect, RichText, Sense, TextEdit, Ui, pos2, vec2,
};
use eframe::egui::{
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
};
use std::collections::HashSet;

const ROW: f32 = 23.0;
const MIN_COLUMN: f32 = 28.0;

pub type Outcome = Option<(String, Value)>;

#[derive(Default)]
pub struct Pass {
    pub live: bool,
    pub focus: bool,
}

impl Pass {
    fn give_focus(&mut self, ui: &Ui, field: &egui::Response, value: &str) {
        if !std::mem::take(&mut self.focus) {
            return;
        }
        field.request_focus();
        let mut state = TextEditState::load(ui.ctx(), field.id).unwrap_or_default();
        let all = CCursorRange::two(CCursor::new(0), CCursor::new(value.chars().count()));
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), field.id);
    }
}

pub fn draw_all(ui: &mut Ui, theme: &Theme, widgets: &mut [Widget], pass: &mut Pass) -> Outcome {
    let mut outcome = None;
    for (index, widget) in widgets.iter_mut().enumerate() {
        let result = ui.push_id(index, |ui| draw(ui, theme, widget, pass)).inner;
        outcome = outcome.or(result);
    }
    outcome
}

pub fn values(widgets: &[Widget]) -> Vec<(String, Value)> {
    let mut found = Vec::new();
    for widget in widgets {
        match widget {
            Widget::Row(children) => found.extend(values(children)),
            Widget::Input { id, value, .. } | Widget::TextArea { id, value, .. } => {
                found.push((id.clone(), Value::Text(value.clone())));
            }
            Widget::Checkbox { id, value, .. } => found.push((id.clone(), Value::Checked(*value))),
            Widget::Choice { id, selected, .. } => found.push((id.clone(), Value::Selected(*selected))),
            Widget::List {
                id,
                selected: Some(selected),
                ..
            } => found.push((id.clone(), Value::Selected(*selected))),
            _ => {}
        }
    }
    found
}

pub fn has_text_area(widgets: &[Widget]) -> bool {
    widgets.iter().any(|w| matches!(w, Widget::TextArea { .. }))
}

fn draw(ui: &mut Ui, theme: &Theme, widget: &mut Widget, pass: &mut Pass) -> Outcome {
    match widget {
        Widget::Row(children) => {
            let mut outcome = None;
            ui.horizontal_wrapped(|ui| {
                for (index, child) in children.iter_mut().enumerate() {
                    let result = match child {
                        Widget::Button { .. } | Widget::Checkbox { .. } | Widget::Label(_) => {
                            draw(ui, theme, child, pass)
                        }
                        _ => ui.push_id(index, |ui| draw(ui, theme, child, pass)).inner,
                    };
                    outcome = outcome.take().or(result);
                }
            });
            return outcome;
        }
        Widget::Heading(text) => {
            super::heading(ui, &arrange(text));
        }
        Widget::Label(text) => {
            ui.add(egui::Label::new(arrange(text)).wrap());
        }
        Widget::Code(text) => {
            let text = RichText::new(text.as_str()).monospace().size(12.5);
            ui.add(egui::Label::new(text).wrap().selectable(true));
        }
        Widget::Separator => {
            ui.separator();
        }
        Widget::Button { id, label } => {
            let button = Button::new(arrange(label)).wrap_mode(egui::TextWrapMode::Extend);
            if ui.add(button).clicked() {
                return Some((id.clone(), Value::Clicked));
            }
        }
        Widget::Input { id, label, value } => {
            caption(ui, label);
            let field = TextEdit::singleline(value)
                .desired_width(f32::INFINITY)
                .margin(vec2(8.0, 5.0));
            let response = ui.add(field);
            pass.give_focus(ui, &response, value);
            if response.changed() && pass.live {
                return Some((id.clone(), Value::Text(value.clone())));
            }
        }
        Widget::TextArea { id, label, value } => {
            caption(ui, label);
            let field = TextEdit::multiline(value)
                .font(FontId::new(12.5, FontFamily::Monospace))
                .desired_width(f32::INFINITY)
                .desired_rows(8)
                .margin(vec2(8.0, 6.0));
            let area = egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| ui.add(field));
            pass.give_focus(ui, &area.inner, value);
            if area.inner.changed() && pass.live {
                return Some((id.clone(), Value::Text(value.clone())));
            }
        }
        Widget::Checkbox { id, label, value } => {
            if ui.checkbox(value, arrange(label)).changed() {
                return Some((id.clone(), Value::Checked(*value)));
            }
        }
        Widget::Choice {
            id,
            label,
            options,
            selected,
        } => {
            caption(ui, label);
            let before = *selected;
            let current = options.get(before).map(|o| arrange(o).into_owned()).unwrap_or_default();
            ComboBox::from_id_salt(id.as_str())
                .selected_text(current)
                .width((ui.available_width() - 2.0 * ui.spacing().button_padding.x).clamp(40.0, 320.0))
                .show_ui(ui, |ui| {
                    for (index, option) in options.iter().enumerate() {
                        ui.selectable_value(selected, index, arrange(option));
                    }
                });
            if *selected != before {
                return Some((id.clone(), Value::Selected(*selected)));
            }
        }
        Widget::List { id, items, selected } => {
            let clicked = rows(ui, theme, items.len(), *selected, |ui, index, area| {
                cell(ui, theme, area, &items[index], false);
            });
            if let Some(index) = clicked {
                *selected = Some(index);
                return Some((id.clone(), Value::Selected(index)));
            }
        }
        Widget::Tree { id, nodes } => {
            return tree(ui, theme, nodes).map(|index| (id.clone(), Value::Selected(index)));
        }
        Widget::Table { id, columns, rows } => {
            return table(ui, theme, columns, rows).map(|index| (id.clone(), Value::Selected(index)));
        }
    }
    None
}

fn caption(ui: &mut Ui, label: &str) {
    if !label.is_empty() {
        super::muted(ui, arrange(label));
    }
}

fn cell(ui: &Ui, theme: &Theme, area: Rect, text: &str, muted: bool) {
    let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    let line: String = text.chars().take_while(|c| *c != '\n').take(400).collect();
    let color = if muted { theme.muted } else { theme.text };
    painter.text(
        pos2(area.left() + 6.0, area.center().y),
        Align2::LEFT_CENTER,
        arrange(&line),
        FontId::proportional(12.5),
        color,
    );
}

fn rows(
    ui: &mut Ui,
    theme: &Theme,
    count: usize,
    selected: Option<usize>,
    mut paint: impl FnMut(&mut Ui, usize, Rect),
) -> Option<usize> {
    let size = vec2(ui.available_width(), count as f32 * ROW);
    let (area, response) = ui.allocate_exact_size(size, Sense::click());
    let row_at = |y: f32| ((y - area.top()) / ROW).max(0.0) as usize;
    let visible = ui.clip_rect();
    let hovered = response.hover_pos().map(|p| row_at(p.y));
    for index in row_at(visible.top())..(row_at(visible.bottom()) + 1).min(count) {
        let top = area.top() + index as f32 * ROW;
        let line = Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), ROW));
        if selected == Some(index) || hovered == Some(index) {
            let color = if selected == Some(index) {
                theme.accent.gamma_multiply(0.18)
            } else {
                theme.hover()
            };
            ui.painter()
                .rect_filled(line, CornerRadius::same(theme::RADIUS_SMALL), color);
        }
        paint(ui, index, line);
    }
    let clicked = response.clicked().then(|| response.interact_pointer_pos()).flatten();
    clicked.map(|p| row_at(p.y)).filter(|index| *index < count)
}

fn tree(ui: &mut Ui, theme: &Theme, nodes: &[TreeNode]) -> Option<usize> {
    let state = ui.scope_id().with("closed");
    let mut closed: HashSet<usize> = ui.data(|data| data.get_temp(state)).unwrap_or_default();
    let mut shown = Vec::with_capacity(nodes.len());
    let mut hidden_below = usize::MAX;
    for (index, node) in nodes.iter().enumerate() {
        if node.depth > hidden_below {
            continue;
        }
        hidden_below = if closed.contains(&index) {
            node.depth
        } else {
            usize::MAX
        };
        shown.push(index);
    }
    let has_children = |index: usize| nodes.get(index + 1).is_some_and(|next| next.depth > nodes[index].depth);
    let arrow = |area: Rect, depth: usize| area.left() + depth as f32 * 14.0;
    let clicked = rows(ui, theme, shown.len(), None, |ui, row, area| {
        let node = &nodes[shown[row]];
        let left = arrow(area, node.depth);
        if has_children(shown[row]) {
            let icon = if closed.contains(&shown[row]) {
                super::icons::Icon::ChevronRight
            } else {
                super::icons::Icon::ChevronDown
            };
            let place = Rect::from_center_size(pos2(left + 8.0, area.center().y), egui::Vec2::splat(12.0));
            icon.paint(ui.painter(), place, theme.muted);
        }
        let label = ui.painter().with_clip_rect(area.intersect(ui.clip_rect())).text(
            pos2(left + 18.0, area.center().y),
            Align2::LEFT_CENTER,
            arrange(&node.label),
            FontId::proportional(12.5),
            theme.text,
        );
        cell(ui, theme, area.with_min_x(label.right() + 4.0), &node.detail, true);
    });
    let row = clicked?;
    let index = shown[row];
    let pointer = ui.input(|i| i.pointer.interact_pos()).unwrap_or_default();
    let left = arrow(ui.min_rect(), nodes[index].depth);
    if has_children(index) && pointer.x < left + 18.0 {
        if !closed.remove(&index) {
            closed.insert(index);
        }
        ui.data_mut(|data| data.insert_temp(state, closed));
        return None;
    }
    Some(index)
}

fn table(ui: &mut Ui, theme: &Theme, columns: &[String], data: &[Vec<String>]) -> Option<usize> {
    let font = FontId::proportional(12.5);
    let measure = |text: &str| {
        let start: String = text.chars().take_while(|c| *c != '\n').take(40).collect();
        let galley = ui
            .painter()
            .layout_no_wrap(arrange(&start).into_owned(), font.clone(), theme.text);
        galley.size().x + 14.0
    };
    let widths: Vec<f32> = (0..columns.len())
        .map(|column| {
            let cells = data.iter().take(200).filter_map(|row| row.get(column));
            cells
                .map(|text| measure(text))
                .fold(measure(&columns[column]).max(MIN_COLUMN), f32::max)
        })
        .collect();
    let total: f32 = widths.iter().sum();
    egui::ScrollArea::horizontal()
        .show(ui, |ui| {
            let width = total.max(ui.available_width());
            ui.set_min_width(width);
            let stretch = width / total.max(1.0);
            let paint = |ui: &Ui, area: Rect, texts: &[String], muted: bool| {
                let mut x = area.left();
                for (text, width) in texts.iter().zip(&widths) {
                    let right = x + width * stretch;
                    cell(
                        ui,
                        theme,
                        Rect::from_min_max(pos2(x, area.top()), pos2(right - 4.0, area.bottom())),
                        text,
                        muted,
                    );
                    x = right;
                }
            };
            let (header, _) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
            paint(ui, header, columns, true);
            ui.painter()
                .hline(header.x_range(), header.bottom(), egui::Stroke::new(1.0, theme.border));
            rows(ui, theme, data.len(), None, |ui, index, area| {
                paint(ui, area, &data[index], false)
            })
        })
        .inner
}

pub fn switch(ui: &mut Ui, theme: &Theme, on: bool, label: &str) -> egui::Response {
    let (area, mut response) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if response.clicked() {
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, on, label));
    let how = ui.ctx().animate_bool_responsive(response.id, on);
    let track = if on {
        theme.accent
    } else {
        theme.muted.gamma_multiply(0.45)
    };
    ui.painter().rect_filled(area, 10.0, track);
    let x = egui::lerp(area.left() + 10.0..=area.right() - 10.0, how);
    let knob = if on { theme.on_accent } else { theme.raised };
    ui.painter().circle_filled(pos2(x, area.center().y), 7.0, knob);
    if response.has_focus() {
        let stroke = egui::Stroke::new(1.5, theme.accent);
        ui.painter()
            .rect_stroke(area.expand(2.0), 12.0, stroke, egui::StrokeKind::Outside);
    }
    response
}

pub fn link(ui: &mut Ui, theme: &Theme, label: &str) -> bool {
    let text = RichText::new(label).size(12.5).color(theme.muted);
    ui.add(Button::new(text).frame(false)).clicked()
}
