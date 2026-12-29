use super::{
    OpenDocument,
    layout::dim,
    view::{BLINK, EditorView, FOLD_WIDTH, Gutter, Line, MARGIN_WIDTH, Scene, TEXT_PADDING, number_font},
};
use crate::ui::theme::Theme;
use crate::{
    settings::CaretStyle,
    ui::icons::{Icon, centered},
};
use bytepad_core::{
    document::{LineChange, Pane},
    text,
};
use bytepad_plugin::LineTone;
use eframe::egui::Color32;
use eframe::egui::{self, Align2, CornerRadius, FontFamily, FontId, Rect, Stroke, Ui, Vec2, pos2, vec2};
use std::{ops::Range, time::Duration};

impl EditorView {
    pub(super) fn paint_line_end(&self, painter: &egui::Painter, scene: &Scene<'_>, open: &OpenDocument, line: &Line) {
        let Scene {
            settings,
            metrics,
            origin,
            theme,
            ..
        } = *scene;
        let Some(piece) = line.pieces.last() else {
            return;
        };
        let end = piece.end() + vec2(origin + 4.0, line.top + piece.first_row as f32 * metrics.row_height);
        let center = end + vec2(0.0, metrics.row_height / 2.0);
        let font = FontId::new(metrics.font.size * 0.62, FontFamily::Monospace);
        if open.is_folded(self.pane, line.index) {
            let area = Rect::from_center_size(center + vec2(14.0, 0.0), vec2(22.0, metrics.row_height * 0.62));
            painter.rect_filled(area, 4.0, theme.accent.gamma_multiply(0.25));
            Icon::More.paint(painter, centered(area, 16.0), theme.accent);
        } else if settings.show_eol {
            let slice = open.doc.rope().line(line.index);
            let length = slice.len_chars();
            let label = match (
                length.checked_sub(2).and_then(|i| slice.get_char(i)),
                length.checked_sub(1).and_then(|i| slice.get_char(i)),
            ) {
                (Some('\r'), Some('\n')) => "CRLF",
                (_, Some('\n')) => "LF",
                (_, Some('\r')) => "CR",
                _ => return,
            };
            let galley = painter.layout_no_wrap(label.into(), font, theme.muted);
            let area = Rect::from_min_size(center - vec2(0.0, galley.size().y / 2.0), galley.size());
            painter.rect_filled(area.expand2(vec2(3.0, 1.0)), 3.0, theme.guide);
            painter.galley(area.min, galley, theme.muted);
        }
        if settings.show_wrap_symbol {
            for piece in &line.pieces {
                for row in piece.galley.rows.iter().skip(1) {
                    let at = pos2(origin - 7.0, line.top + row.pos.y + metrics.row_height / 2.0);
                    Icon::WrapMark.paint(painter, Rect::from_center_size(at, Vec2::splat(12.0)), theme.muted);
                }
            }
        }
    }

    pub(super) fn paint_carets(
        &mut self,
        ui: &Ui,
        painter: &egui::Painter,
        scene: &Scene<'_>,
        open: &OpenDocument,
        lines: &[Line],
        focused: bool,
    ) {
        let Scene {
            settings,
            theme,
            metrics,
            origin,
            rect,
            ..
        } = *scene;
        let now = ui.input(|i| i.time);
        self.caret_rect = None;
        let selections = open.doc.selections(self.pane);
        let phase = ((now - self.blink_from) / BLINK) as i64;
        let on = !settings.caret_blink || phase % 2 == 0;
        for (index, selection) in selections.iter().enumerate() {
            let head = selection.head;
            let position = lines.partition_point(|l| l.start <= head);
            let Some(line) = position.checked_sub(1).map(|i| &lines[i]) else {
                continue;
            };
            let column = head - line.start;
            if head > line.start + text::content_len(open.doc.rope().line(line.index)) {
                continue;
            }
            let Some(piece) = line.pieces.iter().rev().find(|p| p.contains(column)) else {
                continue;
            };
            let caret = piece
                .caret(column)
                .translate(vec2(origin, line.top + piece.first_row as f32 * metrics.row_height));
            let caret = Rect::from_min_size(caret.min, vec2(0.0, metrics.row_height));
            if index == selections.primary_index() {
                self.caret_rect = Some(caret);
                if !self.preedit.is_empty() {
                    let galley = painter.layout_no_wrap(self.preedit.clone(), metrics.font.clone(), theme.text);
                    let area = Rect::from_min_size(caret.min, vec2(galley.size().x, metrics.row_height));
                    painter.rect_filled(area, 2.0, theme.raised);
                    painter.hline(area.x_range(), area.bottom() - 2.0, Stroke::new(1.5, theme.accent));
                    painter.galley(area.min, galley, theme.text);
                }
            }
            if !focused {
                let faint = Rect::from_min_size(caret.min, vec2(1.0, caret.height()));
                painter.rect_filled(faint, 0.0, dim(theme.muted, 0.5));
            } else if on {
                let width = settings.caret_width.clamp(1.0, 6.0);
                let (area, color) = match settings.caret {
                    CaretStyle::Line => (
                        Rect::from_min_size(caret.min + vec2(-width / 2.0, 1.0), vec2(width, caret.height() - 2.0)),
                        theme.accent,
                    ),
                    CaretStyle::Block => (
                        Rect::from_min_size(caret.min, vec2(metrics.char_width, caret.height())),
                        theme.accent.gamma_multiply(0.5),
                    ),
                    CaretStyle::Underline => (
                        Rect::from_min_size(
                            caret.left_bottom() - vec2(0.0, width + 1.0),
                            vec2(metrics.char_width, width),
                        ),
                        theme.accent,
                    ),
                };
                painter.rect_filled(area, CornerRadius::same(1), color);
            }
        }
        if focused {
            if settings.caret_blink {
                let next = BLINK - (now - self.blink_from).rem_euclid(BLINK);
                ui.ctx().request_repaint_after(Duration::from_secs_f64(next.max(0.02)));
            }
            if !open.doc.is_read_only() {
                let cursor_rect = self
                    .caret_rect
                    .unwrap_or(Rect::from_min_size(rect.min, vec2(1.0, metrics.row_height)));
                ui.ctx().output_mut(|o| {
                    o.ime = Some(egui::output::IMEOutput {
                        purpose: egui::IMEPurpose::Normal,
                        rect,
                        cursor_rect,
                        should_interrupt_composition: false,
                    });
                });
            }
        }
    }

    pub(super) fn paint_gutter(&self, painter: &egui::Painter, scene: &Scene<'_>, open: &OpenDocument, lines: &[Line]) {
        let Scene {
            settings,
            theme,
            rect,
            text_rect,
            ..
        } = *scene;
        let Gutter {
            margin_x,
            number_right,
            change_x,
            fold_x,
        } = scene.gutter;
        let row_height = scene.metrics.row_height;
        let right = text_rect.left() - TEXT_PADDING;
        let caret_line = open.doc.caret_line(self.pane);
        let font = number_font(settings);
        let hovering = painter
            .ctx()
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| rect.contains(p) && p.x < right);
        for line in lines {
            let row = Rect::from_min_size(pos2(rect.left(), line.top), vec2(right - rect.left(), row_height));
            let middle = row.center().y;
            if settings.show_bookmarks && open.doc.is_bookmarked(line.index) {
                let area = Rect::from_center_size(
                    pos2(margin_x + MARGIN_WIDTH / 2.0, middle),
                    Vec2::splat(row_height.min(16.0)),
                );
                Icon::Bookmark.paint(painter, area, theme.accent);
            }
            if settings.show_line_numbers {
                let color = if line.index == caret_line {
                    theme.text
                } else {
                    dim(theme.muted, 0.75)
                };
                painter.text(
                    pos2(number_right, middle),
                    Align2::RIGHT_CENTER,
                    line.index + 1,
                    font.clone(),
                    color,
                );
            }
            let height = open.text_rows(self.pane, line.index) as f32 * row_height;
            if settings.show_changes
                && let Some(change) = open.doc.line_change(line.index)
            {
                let color = match change {
                    LineChange::Unsaved => theme.warning,
                    LineChange::Saved => theme.success,
                };
                let bar = Rect::from_min_size(pos2(change_x + 1.0, line.top), vec2(3.0, height));
                painter.rect_filled(bar, 1.0, color);
            }
            if settings.show_folding && open.syntax.is_fold_header(open.doc.rope(), line.index) {
                let folded = open.is_folded(self.pane, line.index);
                if folded || hovering {
                    let icon = if folded { Icon::ChevronRight } else { Icon::ChevronDown };
                    let area = centered(
                        Rect::from_min_size(pos2(fold_x, line.top), vec2(FOLD_WIDTH, row_height)),
                        14.0,
                    );
                    icon.paint(painter, area, if folded { theme.accent } else { theme.muted });
                }
            }
        }
    }
}

pub(super) fn paint_spaces(painter: &egui::Painter, scene: &Scene<'_>, line: &Line) {
    let Scene {
        metrics, origin, theme, ..
    } = *scene;
    let color = dim(theme.muted, 0.6);
    let left = painter.clip_rect().left();
    let right = painter.clip_rect().right();
    for (column, c) in line.content.chars().enumerate() {
        if c != ' ' && c != '\t' && c != '\u{a0}' {
            continue;
        }
        let Some(piece) = line.pieces.first() else {
            return;
        };
        for area in piece.rects(column..column + 1, metrics.row_height) {
            let area = area.translate(vec2(origin, line.top));
            if area.right() < left || area.left() > right {
                continue;
            }
            if c == '\t' {
                let y = area.center().y;
                let tip = pos2(area.right() - 2.0, y);
                painter.line_segment([pos2(area.left() + 2.0, y), tip], Stroke::new(1.0, color));
                painter.line_segment([tip - vec2(3.0, 3.0), tip], Stroke::new(1.0, color));
                painter.line_segment([tip - vec2(3.0, -3.0), tip], Stroke::new(1.0, color));
            } else {
                painter.circle_filled(area.center(), (metrics.font.size * 0.07).max(0.8), color);
            }
        }
    }
}

pub(super) fn paint_guides(
    painter: &egui::Painter,
    scene: &Scene<'_>,
    open: &OpenDocument,
    pane: Pane,
    lines: &[Line],
) {
    let Scene {
        metrics, origin, theme, ..
    } = *scene;
    let width = metrics.tab_width.max(1);
    let depth_of = |content: &str| {
        let indent = text::indentation(content);
        (indent.len() < content.len()).then(|| {
            indent
                .chars()
                .fold(0, |column, c| text::advance_column(column, c, width))
        })
    };
    let mut depths: Vec<Option<usize>> = lines.iter().map(|l| depth_of(&l.content)).collect();
    for index in 0..depths.len() {
        if depths[index].is_none() {
            let before = index.checked_sub(1).and_then(|i| depths[i]).unwrap_or(0);
            let after = depths[index..].iter().flatten().next().copied().unwrap_or(0);
            depths[index] = Some(before.min(after));
        }
    }
    for (line, depth) in lines.iter().zip(depths) {
        let height = open.text_rows(pane, line.index) as f32 * metrics.row_height;
        let mut column = width;
        while column < depth.unwrap_or(0) {
            let x = (origin + column as f32 * metrics.char_width).round() + 0.5;
            painter.vline(x, line.top..=line.top + height, Stroke::new(1.0, theme.guide));
            column += width;
        }
    }
}

pub(super) fn tone_color(theme: &Theme, tone: LineTone) -> Color32 {
    match tone {
        LineTone::Added => theme.success,
        LineTone::Removed | LineTone::Error => theme.danger,
        LineTone::Changed | LineTone::Warning => theme.warning,
        LineTone::Info => theme.accent,
        LineTone::Muted => theme.muted,
    }
}

pub(super) fn overlapping<T>(
    items: &[(Range<usize>, T)],
    start: usize,
    end: usize,
) -> impl Iterator<Item = &(Range<usize>, T)> {
    let from = items.partition_point(|item| item.0.end < start);
    items[from..].iter().take_while(move |item| item.0.start <= end)
}

pub(super) fn paint_line_tones(
    painter: &egui::Painter,
    scene: &Scene<'_>,
    open: &OpenDocument,
    pane: Pane,
    lines: &[Line],
) {
    let Scene {
        rect, theme, metrics, ..
    } = *scene;
    let band = |top: f32, rows: usize, color: Color32| {
        let bottom = top + rows as f32 * metrics.row_height;
        let area = Rect::from_min_max(pos2(rect.left(), top), pos2(scene.text_rect.right(), bottom));
        painter.rect_filled(area, 0.0, color);
    };
    let blank = theme.muted.gamma_multiply(0.1);
    if let Some(first) = lines.first().filter(|line| line.index == 0) {
        let lead = open.lead();
        band(first.top - lead as f32 * metrics.row_height, lead, blank);
    }
    for line in lines {
        let rows = open.text_rows(pane, line.index);
        for decorations in open.decorations() {
            if let Ok(index) = decorations.lines.binary_search_by_key(&line.index, |item| item.0) {
                let color = tone_color(theme, decorations.lines[index].1);
                band(line.top, rows, color.gamma_multiply(0.15));
            }
        }
        band(
            line.top + rows as f32 * metrics.row_height,
            open.gap_after(line.index),
            blank,
        );
    }
}
