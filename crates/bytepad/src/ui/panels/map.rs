use crate::app::App;
use bytepad_core::{
    document::{DocumentId, Pane},
    text,
};
use bytepad_syntax::Style;
use eframe::egui::{self, Panel, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};

const ROW: f32 = 2.5;
const COLUMN: f32 = 1.05;
const WIDTH: f32 = 110.0;

pub fn show(app: &mut App, ui: &mut Ui, pane: Pane, id: DocumentId) {
    let frame = egui::Frame::new().fill(app.theme.editor);
    let panel = Panel::right(("map", pane))
        .exact_size(WIDTH)
        .resizable(false)
        .show_separator_line(false)
        .frame(frame);
    panel.show(ui, |ui| {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let rows_visible = app.panes[pane as usize].view.rows_visible as f64;
        let theme = &app.theme;
        let Some(open) = app.docs.get_mut(&id) else {
            return;
        };
        let total = open.map(pane).total() as f64;
        let scroll = open.doc.view(pane).scroll.1;
        let capacity = f64::from(rect.height() / ROW);
        let limit = (total - rows_visible).max(1.0);
        let offset = (scroll / limit).clamp(0.0, 1.0) * (total - capacity).max(0.0);
        let painter = ui.painter().with_clip_rect(rect);
        painter.vline(rect.left(), rect.y_range(), Stroke::new(1.0, theme.guide));
        let mut spans = Vec::new();
        let mut shapes = Vec::new();
        let (mut line, _) = open.map(pane).line_at(offset as usize);
        while line < open.doc.rope().len_lines() {
            let row = open.map(pane).row_of(line) as f64;
            let y = rect.top() + ((row - offset) * f64::from(ROW)) as f32;
            if y > rect.bottom() {
                break;
            }
            if open.map(pane).is_visible(line) {
                let slice = open.doc.rope().line(line);
                if slice.len_chars() < 2000 {
                    let content = text::line_text(open.doc.rope(), line);
                    open.syntax.spans(line, &content, &mut spans);
                    let mut bar = |from: usize, to: usize, style: Style| {
                        let piece = &content[from..to];
                        let lead = piece.len() - piece.trim_start().len();
                        let trimmed = piece.trim();
                        if trimmed.is_empty() {
                            return;
                        }
                        let x = rect.left() + 6.0 + (from + lead) as f32 * COLUMN;
                        if x > rect.right() {
                            return;
                        }
                        let size = vec2(trimmed.len() as f32 * COLUMN, ROW - 0.9);
                        let color = theme.token(style).color.gamma_multiply(0.6);
                        shapes.push(Shape::rect_filled(
                            Rect::from_min_size(pos2(x, y), size),
                            0.0,
                            color,
                        ));
                    };
                    let mut at = 0;
                    for span in &spans {
                        bar(at, span.start as usize, Style::Default);
                        bar(span.start as usize, span.end as usize, span.style);
                        at = span.end as usize;
                    }
                    bar(at, content.len(), Style::Default);
                }
            }
            line += 1;
        }
        painter.extend(shapes);
        let top = rect.top() + ((scroll - offset) * f64::from(ROW)) as f32;
        let window = Rect::from_min_size(
            pos2(rect.left() + 1.0, top),
            vec2(WIDTH, (rows_visible * f64::from(ROW)) as f32),
        );
        let strength = if response.hovered() || response.dragged() {
            0.16
        } else {
            0.09
        };
        painter.rect_filled(window, 2.0, theme.text.gamma_multiply(strength));
        if let Some(pointer) = response
            .interact_pointer_pos()
            .filter(|_| response.dragged() || response.is_pointer_button_down_on())
        {
            let shown = total.min(capacity).max(1.0);
            let fraction = f64::from((pointer.y - rect.top()) / ROW) / shown;
            open.doc.view_mut(pane).scroll.1 =
                (fraction * total - rows_visible / 2.0).clamp(0.0, limit);
            ui.ctx().request_repaint();
        }
    });
}
