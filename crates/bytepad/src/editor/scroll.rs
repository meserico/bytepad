use super::{
    OpenDocument,
    pointer::Drag,
    view::{EditorView, SCROLLBAR, Scene},
};
use bytepad_core::document::{LineChange, Pane};
use eframe::egui::{self, Color32, Rect, Ui, pos2, vec2};

impl EditorView {
    pub(super) fn horizontal_track(&self, scene: &Scene<'_>) -> Option<Rect> {
        let Scene {
            rect,
            text_rect,
            metrics,
            ..
        } = *scene;
        (metrics.wrap.is_none() && self.content_width + 20.0 > text_rect.width()).then(|| {
            Rect::from_min_max(
                pos2(text_rect.left(), rect.bottom() - SCROLLBAR),
                pos2(text_rect.right(), rect.bottom()),
            )
        })
    }

    pub(super) fn horizontal_thumb(&self, scene: &Scene<'_>, open: &OpenDocument) -> Rect {
        let text_rect = scene.text_rect;
        let Some(track) = self.horizontal_track(scene) else {
            return Rect::NOTHING;
        };
        let content = self.content_width + 40.0;
        let width = (track.width() * track.width() / content).clamp(36.0, track.width());
        let room = (content - text_rect.width()).max(1.0);
        let fraction = (open.doc.view(self.pane).scroll.0 / room).clamp(0.0, 1.0);
        let left = track.left() + (track.width() - width) * fraction;
        Rect::from_min_size(pos2(left, track.top() + 3.0), vec2(width, SCROLLBAR - 6.0))
    }

    pub(super) fn paint_scrollbars(
        &self,
        ui: &Ui,
        painter: &egui::Painter,
        scene: &Scene<'_>,
        open: &OpenDocument,
    ) {
        let Scene {
            rect,
            text_rect,
            metrics,
            theme,
            ..
        } = *scene;
        let max_scroll = max_scroll(scene, open, self.pane);
        let view_rows = rect.height() / metrics.row_height;
        let track = Rect::from_min_max(pos2(text_rect.right(), rect.top()), rect.max);
        let hovered = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| track.contains(p));
        let active = matches!(self.drag, Some(Drag::Scroll { .. }));
        let total = open.map(self.pane).total().max(1) as f32;
        let y_of = |line: usize| {
            track.top()
                + open.map(self.pane).row_of(line) as f32 / total.max(view_rows) * track.height()
        };
        let tick = |line: usize, x: f32, width: f32, color: Color32| {
            let area = Rect::from_min_size(pos2(track.left() + x, y_of(line)), vec2(width, 2.0));
            painter.rect_filled(area, 0.0, color);
        };
        for line in open.doc.changed_lines().into_iter().take(2000) {
            let color = if open.doc.line_change(line) == Some(LineChange::Saved) {
                theme.success
            } else {
                theme.warning
            };
            tick(line, 0.0, 3.0, color);
        }
        for (style, color) in theme.marks.iter().enumerate() {
            for mark in open.doc.marks(style).iter().take(2000) {
                tick(
                    open.doc.rope().char_to_line(mark.start),
                    4.0,
                    5.0,
                    color.to_opaque(),
                );
            }
        }
        for line in open.doc.bookmarked_lines() {
            tick(line, 3.0, 8.0, theme.accent);
        }
        if max_scroll > 0.0 {
            let thumb = thumb_rect(
                track,
                open.doc.view(self.pane).scroll.1,
                max_scroll,
                view_rows,
                total,
            );
            let strength = if active {
                0.5
            } else if hovered {
                0.38
            } else {
                0.2
            };
            painter.rect_filled(
                thumb.shrink2(vec2(3.0, 0.0)),
                3.0,
                theme.text.gamma_multiply(strength),
            );
        }
        if self.horizontal_track(scene).is_some() {
            let thumb = self.horizontal_thumb(scene, open);
            let strength = if matches!(self.drag, Some(Drag::ScrollX { .. })) {
                0.5
            } else {
                0.2
            };
            painter.rect_filled(thumb, 3.0, theme.text.gamma_multiply(strength));
        }
    }
}

pub(super) fn max_scroll(scene: &Scene<'_>, open: &OpenDocument, pane: Pane) -> f64 {
    let Scene {
        rect,
        metrics,
        settings,
        ..
    } = *scene;
    let rows = f64::from(rect.height() / metrics.row_height);
    let slack = if settings.scroll_past_end {
        1.0
    } else {
        rows - 0.5
    };
    (open.map(pane).total() as f64 - slack).max(0.0)
}

pub(super) fn scroll_thumb(scene: &Scene<'_>, open: &OpenDocument, pane: Pane) -> (Rect, Rect) {
    let Scene { rect, metrics, .. } = *scene;
    let track = Rect::from_min_max(pos2(rect.right() - SCROLLBAR, rect.top()), rect.max);
    let limit = max_scroll(scene, open, pane);
    let total = open.map(pane).total().max(1) as f32;
    let thumb = thumb_rect(
        track,
        open.doc.view(pane).scroll.1,
        limit,
        rect.height() / metrics.row_height,
        total,
    );
    (track, thumb)
}

fn thumb_rect(track: Rect, scroll: f64, max_scroll: f64, view_rows: f32, total: f32) -> Rect {
    let height =
        (track.height() * view_rows / total.max(view_rows)).clamp(28.0, track.height().max(28.0));
    let fraction = if max_scroll > 0.0 {
        (scroll / max_scroll) as f32
    } else {
        0.0
    };
    let top = track.top() + (track.height() - height) * fraction.clamp(0.0, 1.0);
    Rect::from_min_size(pos2(track.left(), top), vec2(track.width(), height))
}
