use super::{
    OpenDocument,
    highlight::GIANT_LINE,
    input::{EditorEvent, translate},
    layout::{Metrics, Piece},
    paint::{overlapping, paint_guides, paint_line_tones, paint_spaces, tone_color},
    pointer::Drag,
};
use crate::{settings::Settings, ui::theme::Theme};
use bytepad_core::{
    document::{Document, Pane},
    search::{Matcher, Query},
    selection::{Selection, Selections},
    text,
};
use eframe::egui::{
    self, Color32, EventFilter, FontFamily, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::{
    ops::Range,
    sync::LazyLock,
    time::{Duration, Instant},
};

const LEX_BUDGET: Duration = Duration::from_millis(6);
pub(super) const SCROLLBAR: f32 = 12.0;
pub(super) const FOLD_WIDTH: f32 = 16.0;
pub(super) const MARGIN_WIDTH: f32 = 18.0;
pub(super) const TEXT_PADDING: f32 = 8.0;
pub(super) const BLINK: f64 = 0.53;

pub(super) static LINKS: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        r#"(?i)\b(?:https?|ftp|file)://[^\s<>"'`{}|\\^]*[^\s<>"'`{}|\\^.,;:!?)\]]|\bmailto:[\w.+-]+@[\w-]+\.[\w.-]*\w"#,
    )
    .unwrap_or_else(|error| unreachable!("{error}"))
});

pub struct EditorView {
    pub(super) pane: Pane,
    pub(super) drag: Option<Drag>,
    reveal: bool,
    pub(super) blink_from: f64,
    pub(super) content_width: f32,
    revision: u64,
    pub(super) column_block: Option<((usize, usize), (usize, usize))>,
    pub(super) preedit: String,
    metrics: Option<Metrics>,
    pub rows_visible: usize,
    pub caret_rect: Option<Rect>,
    pub anchor: Option<usize>,
}

pub struct EditorContext<'a> {
    pub settings: &'a Settings,
    pub theme: &'a Theme,
    pub active: bool,
    pub search: Option<&'a Matcher>,
    pub capture_keys: bool,
}

pub struct EditorOutput {
    pub response: Response,
    pub events: Vec<EditorEvent>,
    pub link: Option<String>,
    pub scrolled: bool,
    pub zoom: i32,
}

pub(super) struct Line {
    pub index: usize,
    pub top: f32,
    pub start: usize,
    pub content: String,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Copy)]
pub(super) struct Gutter {
    pub margin_x: f32,
    pub number_right: f32,
    pub change_x: f32,
    pub fold_x: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Scene<'a> {
    pub settings: &'a Settings,
    pub theme: &'a Theme,
    pub metrics: &'a Metrics,
    pub gutter: Gutter,
    pub rect: Rect,
    pub text_rect: Rect,
    pub origin: f32,
}

struct Extent {
    rows: Range<usize>,
    scroll_x: f32,
    width: f32,
}

pub(super) fn number_font(settings: &Settings) -> FontId {
    FontId::new((settings.editor_font_size() * 0.88).max(6.0), FontFamily::Monospace)
}

impl EditorView {
    pub fn new(pane: Pane) -> Self {
        Self {
            pane,
            drag: None,
            reveal: false,
            blink_from: 0.0,
            content_width: 0.0,
            revision: 0,
            column_block: None,
            preedit: String::new(),
            metrics: None,
            rows_visible: 30,
            caret_rect: None,
            anchor: None,
        }
    }

    pub fn id(pane: Pane) -> egui::Id {
        egui::Id::unique(("editor", pane))
    }

    pub fn reveal(&mut self) {
        self.reveal = true;
        self.column_block = None;
    }

    pub fn reset(&mut self) {
        self.content_width = 0.0;
        self.drag = None;
        self.column_block = None;
        self.reveal = false;
    }

    fn measure(ctx: &egui::Context, settings: &Settings, open: &OpenDocument, width: f32) -> Metrics {
        let font = FontId::new(settings.editor_font_size(), FontFamily::Monospace);
        let (char_width, natural) = ctx.fonts_mut(|f| (f.glyph_width(&font, '0'), f.row_height(&font)));
        let row_height = (font.size * settings.line_height).max(natural).round();
        let char_width = char_width.max(1.0);
        let columns = ((width - TEXT_PADDING) / char_width).floor().max(10.0) as usize;
        Metrics {
            font,
            char_width,
            row_height,
            tab_width: open.indent(settings).width,
            wrap: (settings.word_wrap && !open.is_aligned()).then_some(columns),
            show_control: settings.show_control,
        }
    }

    fn line_pieces(
        ctx: &egui::Context,
        metrics: &Metrics,
        theme: &Theme,
        open: &mut OpenDocument,
        line: usize,
        extent: Extent,
    ) -> (String, Vec<Piece>) {
        let Extent { rows, scroll_x, width } = extent;
        let rope = open.doc.rope();
        let slice = rope.line(line);
        let length = text::content_len(slice);
        if length <= GIANT_LINE {
            let content = slice.slice(..length).to_string();
            let mut spans = Vec::new();
            open.syntax.spans(line, &content, &mut spans);
            let piece = Piece::build(ctx, metrics, theme, &content, &spans, metrics.wrap.is_some());
            return (content, vec![piece]);
        }
        let mut pieces = Vec::new();
        let mut push = |start: usize, end: usize, first_row: usize, x: f32| {
            let content = slice.slice(start..end).to_string();
            let mut piece = Piece::build(ctx, metrics, theme, &content, &[], false);
            piece.start = start;
            piece.first_row = first_row;
            piece.x = x;
            pieces.push(piece);
        };
        match metrics.wrap {
            Some(columns) => {
                let last = length.div_ceil(columns);
                for row in rows.start.min(last - 1)..rows.end.clamp(1, last) {
                    push(row * columns, ((row + 1) * columns).min(length), row, 0.0);
                }
            }
            None => {
                let first = ((scroll_x / metrics.char_width) as usize)
                    .saturating_sub(16)
                    .min(length);
                let count = (width / metrics.char_width) as usize + 48;
                push(first, (first + count).min(length), 0, first as f32 * metrics.char_width);
            }
        }
        (String::new(), pieces)
    }

    pub fn show(&mut self, ui: &mut Ui, open: &mut OpenDocument, context: &EditorContext<'_>) -> EditorOutput {
        let (settings, theme, pane) = (context.settings, context.theme, self.pane);
        let ctx = ui.ctx().clone();
        let rect = ui.available_rect_before_wrap();
        let id = Self::id(pane);
        ui.advance_cursor_after_rect(rect);
        let response = ui.interact(rect, id, Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, open.doc.title.as_str()));
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(rect, 0.0, theme.editor);

        let digits = open.doc.rope().len_lines().to_string().len().max(3);
        let number_font = number_font(settings);
        let digit_width = ctx.fonts_mut(|f| f.glyph_width(&number_font, '0'));
        let mut gutter = 6.0;
        let margin_x = rect.left() + gutter * 0.5;
        if settings.show_bookmarks {
            gutter += MARGIN_WIDTH;
        }
        if settings.show_line_numbers {
            gutter += digits as f32 * digit_width + 8.0;
        }
        let number_right = rect.left() + gutter - 2.0;
        let change_x = rect.left() + gutter;
        if settings.show_changes {
            gutter += 6.0;
        }
        let fold_x = rect.left() + gutter;
        if settings.show_folding {
            gutter += FOLD_WIDTH;
        }
        let text_rect = Rect::from_min_max(
            pos2(rect.left() + gutter + TEXT_PADDING, rect.top()),
            pos2(rect.right() - SCROLLBAR, rect.bottom()),
        );
        let metrics = Self::measure(&ctx, settings, open, text_rect.width());
        let revision = open.doc.revision();
        if self.metrics.as_ref() != Some(&metrics) || self.revision != revision {
            self.content_width = 0.0;
        }
        self.metrics = Some(metrics.clone());
        self.revision = revision;
        let row_height = metrics.row_height;
        open.sync(pane, metrics.wrap);

        let mut output = EditorOutput {
            response: response.clone(),
            events: Vec::new(),
            link: None,
            scrolled: false,
            zoom: 0,
        };
        let now = ui.input(|i| i.time);
        self.handle_wheel(ui, open, &response, &metrics, &mut output);

        let view_rows = rect.height() / row_height;
        self.rows_visible = (view_rows as usize).max(1);
        if let Some(line) = self.anchor.take() {
            let row = open.map(pane).row_of(line) as f64;
            open.doc.view_mut(pane).scroll.1 = (row - f64::from(view_rows) * 0.35).max(0.0);
        }
        if self.reveal {
            self.scroll_to_caret(&ctx, open, theme, &metrics, text_rect);
            self.reveal = false;
            self.blink_from = now;
        }
        let total = open.map(pane).total();
        let slack = if settings.scroll_past_end {
            1.0
        } else {
            f64::from(view_rows) - 0.5
        };
        let max_scroll = (total as f64 - slack).max(0.0);
        let scroll = &mut open.doc.view_mut(pane).scroll;
        scroll.1 = scroll.1.clamp(0.0, max_scroll);
        if metrics.wrap.is_some() {
            scroll.0 = 0.0;
        }
        let (scroll_x, scroll_y) = *scroll;

        let first_row = scroll_y as usize;
        let (first_line, _) = open.map(pane).line_at(first_row);
        let deadline = Some(Instant::now() + LEX_BUDGET);
        let approximate_last = first_line + self.rows_visible + 2;
        let ready = open.syntax.advance(open.doc.rope(), approximate_last + 1, deadline);
        let done = ready && open.syntax.advance(open.doc.rope(), usize::MAX, deadline);
        if !done || !open.syntax.is_complete() {
            ctx.request_repaint();
        }

        let mut lines: Vec<Line> = Vec::with_capacity(self.rows_visible + 2);
        let first_top = open.map(pane).row_of(first_line) as f64 - scroll_y;
        let mut top = rect.top() + first_top as f32 * row_height;
        let mut index = first_line;
        let mut remeasured = false;
        while top < rect.bottom() && index < open.doc.rope().len_lines() {
            if !open.map(pane).is_visible(index) {
                index += 1;
                continue;
            }
            let above = ((rect.top() - top) / row_height).max(0.0) as usize;
            let below = ((rect.bottom() - top) / row_height).ceil().max(1.0) as usize;
            let (content, pieces) = Self::line_pieces(
                &ctx,
                &metrics,
                theme,
                open,
                index,
                Extent {
                    rows: above..below,
                    scroll_x,
                    width: text_rect.width(),
                },
            );
            let length = text::content_len(open.doc.rope().line(index));
            let rows = if length > GIANT_LINE {
                open.map(pane).rows(index)
            } else {
                pieces.iter().map(Piece::rows).sum::<usize>() + open.gap_after(index)
            };
            remeasured |= open.map_mut(pane).set(index, rows);
            let width = if length > GIANT_LINE {
                length as f32 * metrics.char_width
            } else {
                pieces.iter().map(|p| p.x + p.galley.rect.width()).fold(0.0, f32::max)
            };
            self.content_width = self.content_width.max(width);
            lines.push(Line {
                index,
                top,
                start: open.doc.rope().line_to_char(index),
                content,
                pieces,
            });
            top += rows as f32 * row_height;
            index += 1;
        }
        if remeasured {
            ctx.request_repaint();
        }

        let origin = text_rect.left() - scroll_x;
        let scene = Scene {
            settings,
            theme,
            metrics: &metrics,
            gutter: Gutter {
                margin_x,
                number_right,
                change_x,
                fold_x,
            },
            rect,
            text_rect,
            origin,
        };
        self.handle_pointer(ui, &scene, open, &lines, &mut output);
        self.handle_keyboard(ui, id, context, &metrics, &mut output);

        let doc = &open.doc;
        let caret_line = doc.caret_line(pane);
        let selections = doc.selections(pane);
        let focused = context.active && ui.memory(|m| m.has_focus(id));
        let text_painter = painter.with_clip_rect(Rect::from_min_max(
            pos2(text_rect.left() - TEXT_PADDING * 0.5, rect.top()),
            pos2(text_rect.right(), rect.bottom()),
        ));

        if settings.highlight_current_line && selections.is_empty() {
            for line in lines.iter().filter(|l| l.index == caret_line) {
                let height = open.text_rows(pane, line.index) as f32 * row_height;
                let area = Rect::from_min_max(
                    pos2(rect.left(), line.top),
                    pos2(rect.right() - SCROLLBAR, line.top + height),
                );
                painter.rect_filled(area, 0.0, theme.current_line);
            }
        }
        paint_line_tones(&painter, &scene, open, pane, &lines);
        if settings.edge_column > 0 && metrics.wrap.is_none() {
            let x = origin + settings.edge_column as f32 * metrics.char_width;
            text_painter.vline(x, rect.y_range(), Stroke::new(1.0, theme.guide));
        }
        if settings.show_guides {
            paint_guides(&text_painter, &scene, open, pane, &lines);
        }

        let occurrences = self.occurrence_matcher(doc, settings);
        let brackets = text::matching_bracket(doc.rope(), selections.primary().head).filter(|_| focused);
        for line in &lines {
            let end = line.start + text::content_len(doc.rope().line(line.index));
            let fill = |range: Range<usize>, color: Color32, outline: bool| {
                if range.end < line.start || range.start > end {
                    return;
                }
                let local = range.start.max(line.start) - line.start..range.end.min(end) - line.start;
                for piece in &line.pieces {
                    for area in piece.rects(local.clone(), row_height) {
                        let area = area.translate(vec2(origin, line.top + piece.first_row as f32 * row_height));
                        if outline {
                            text_painter.rect_stroke(
                                area.shrink(0.5),
                                3.0,
                                Stroke::new(1.0, color),
                                StrokeKind::Inside,
                            );
                        } else {
                            text_painter.rect_filled(area, 2.0, color);
                        }
                    }
                }
            };
            for decorations in open.decorations() {
                for (range, tone) in overlapping(&decorations.spans, line.start, end) {
                    fill(range.clone(), tone_color(theme, *tone).gamma_multiply(0.38), false);
                }
            }
            for (style, color) in theme.marks.iter().enumerate() {
                let marks = doc.marks(style);
                let from = marks.partition_point(|m| m.end < line.start);
                for mark in marks[from..].iter().take_while(|m| m.start <= end) {
                    fill(mark.clone(), *color, false);
                }
            }
            if !line.content.is_empty() {
                let to_chars = |range: Range<usize>| {
                    let start = line.start + line.content[..range.start].chars().count();
                    start..start + line.content[range].chars().count()
                };
                if let Some(matcher) = context.search {
                    for found in matcher.iter(&line.content, 0..line.content.len()).take(500) {
                        fill(to_chars(found), theme.warning.gamma_multiply(0.32), false);
                    }
                }
                if let Some(matcher) = &occurrences {
                    for found in matcher.iter(&line.content, 0..line.content.len()).take(500) {
                        let range = to_chars(found);
                        fill(range.clone(), theme.accent.gamma_multiply(0.14), false);
                        fill(range, theme.accent.gamma_multiply(0.55), true);
                    }
                }
            }
            for selection in selections.iter().filter(|s| !s.is_empty()) {
                let color = if context.active {
                    theme.selection
                } else {
                    theme.selection.gamma_multiply(0.6)
                };
                fill(selection.range(), color, false);
                if selection.start() <= end
                    && selection.end() > end
                    && let Some(piece) = line.pieces.last()
                {
                    let at = piece.end() + vec2(origin, line.top + piece.first_row as f32 * row_height);
                    let area = Rect::from_min_size(at, vec2(metrics.char_width * 0.6, row_height));
                    text_painter.rect_filled(area, 2.0, color);
                }
            }
            if let Some((a, b)) = brackets {
                for at in [a, b] {
                    fill(at..at + 1, theme.accent.gamma_multiply(0.25), false);
                    fill(at..at + 1, theme.accent, true);
                }
            }
            for piece in &line.pieces {
                let at = pos2(origin, line.top + piece.first_row as f32 * row_height) + vec2(piece.x, 0.0);
                text_painter.galley(at, piece.galley.clone(), theme.text);
            }
            for decorations in open.decorations() {
                for (range, [r, g, b]) in overlapping(&decorations.colors, line.start, end) {
                    let local = range.start.max(line.start) - line.start..range.end.min(end) - line.start;
                    for piece in &line.pieces {
                        for area in piece.rects(local.clone(), row_height) {
                            let area = area.translate(vec2(origin, line.top + piece.first_row as f32 * row_height));
                            let bar = Rect::from_min_max(pos2(area.left(), area.bottom() - 4.0), area.max);
                            text_painter.rect_filled(bar, 1.5, Color32::from_rgb(*r, *g, *b));
                            text_painter.rect_stroke(bar, 1.5, Stroke::new(0.5, theme.muted), StrokeKind::Outside);
                        }
                    }
                }
            }
            if settings.clickable_links && line.content.contains(':') {
                for link in LINKS.find_iter(&line.content) {
                    let start = line.content[..link.start()].chars().count();
                    let len = link.as_str().chars().count();
                    for piece in &line.pieces {
                        for area in piece.rects(start..start + len, row_height) {
                            let area = area.translate(vec2(origin, line.top));
                            text_painter.hline(area.x_range(), area.bottom() - 3.0, Stroke::new(1.0, theme.accent));
                        }
                    }
                }
            }
            if settings.show_spaces {
                paint_spaces(&text_painter, &scene, line);
            }
            self.paint_line_end(&text_painter, &scene, open, line);
        }

        self.paint_carets(ui, &text_painter, &scene, open, &lines, focused);
        self.paint_gutter(&painter, &scene, open, &lines);
        self.paint_scrollbars(ui, &painter, &scene, open);
        output
    }

    fn occurrence_matcher(&self, doc: &Document, settings: &Settings) -> Option<Matcher> {
        if !settings.highlight_occurrences {
            return None;
        }
        let selection = doc.selections(self.pane).primary();
        if selection.is_empty() || selection.len() > 200 {
            return None;
        }
        let selected = doc.slice(selection.range());
        let is_word = selected
            .chars()
            .all(|c| text::classify(c, &settings.word_chars) == text::CharClass::Word);
        if selected.trim().is_empty() || settings.occurrences_whole_word && !is_word {
            return None;
        }
        Query::literal(
            selected,
            settings.occurrences_match_case,
            settings.occurrences_whole_word,
        )
        .compile()
        .ok()
    }

    fn handle_wheel(
        &mut self,
        ui: &Ui,
        open: &mut OpenDocument,
        response: &Response,
        metrics: &Metrics,
        output: &mut EditorOutput,
    ) {
        if !response.contains_pointer() {
            return;
        }
        let (delta, zoom) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta()));
        if zoom != 1.0 {
            output.zoom = if zoom > 1.0 { 1 } else { -1 };
            return;
        }
        if delta == Vec2::ZERO {
            return;
        }
        let scroll = &mut open.doc.view_mut(self.pane).scroll;
        scroll.1 -= f64::from(delta.y / metrics.row_height);
        let limit = (self.content_width + 40.0 - ui.available_width())
            .max(0.0)
            .max(scroll.0);
        scroll.0 = (scroll.0 - delta.x).clamp(0.0, limit);
        output.scrolled = true;
    }

    fn scroll_to_caret(
        &mut self,
        ctx: &egui::Context,
        open: &mut OpenDocument,
        theme: &Theme,
        metrics: &Metrics,
        text_rect: Rect,
    ) {
        let head = open.doc.selections(self.pane).primary().head;
        let line = open.doc.rope().char_to_line(head);
        open.reveal_line(self.pane, line);
        let column = head - open.doc.rope().line_to_char(line);
        let (row_offset, x) = self.locate(ctx, open, theme, metrics, line, column);
        let row = (open.map(self.pane).row_of(line) + row_offset) as f64;
        let visible = f64::from(text_rect.height() / metrics.row_height);
        let context = 2.0f64.min(visible / 4.0).floor();
        let scroll = &mut open.doc.view_mut(self.pane).scroll;
        let far = row < scroll.1 - visible || row > scroll.1 + visible * 2.0;
        if far {
            scroll.1 = (row - visible * 0.4).max(0.0);
        } else if row < scroll.1 + context {
            scroll.1 = (row - context).max(0.0);
        } else if row + 1.0 + context > scroll.1 + visible {
            scroll.1 = row + 1.0 + context - visible;
        }
        let margin = metrics.char_width * 4.0;
        if x < scroll.0 + margin {
            scroll.0 = (x - margin * 2.0).max(0.0);
        } else if x + margin > scroll.0 + text_rect.width() {
            scroll.0 = x + margin * 2.0 - text_rect.width();
        }
        self.content_width = self.content_width.max(x);
    }

    fn locate(
        &self,
        ctx: &egui::Context,
        open: &mut OpenDocument,
        theme: &Theme,
        metrics: &Metrics,
        line: usize,
        column: usize,
    ) -> (usize, f32) {
        if text::content_len(open.doc.rope().line(line)) > GIANT_LINE {
            return match metrics.wrap {
                Some(columns) => (column / columns, (column % columns) as f32 * metrics.char_width),
                None => (0, column as f32 * metrics.char_width),
            };
        }
        let (_, pieces) = Self::line_pieces(
            ctx,
            metrics,
            theme,
            open,
            line,
            Extent {
                rows: 0..1,
                scroll_x: 0.0,
                width: 0.0,
            },
        );
        let caret = pieces[0].caret(column);
        ((caret.center().y / metrics.row_height) as usize, caret.left())
    }

    pub fn move_rows(
        &mut self,
        ctx: &egui::Context,
        open: &mut OpenDocument,
        theme: &Theme,
        rows: isize,
        extend: bool,
    ) {
        let Some(metrics) = self.metrics.clone() else {
            return;
        };
        let selections = open.doc.selections(self.pane).clone();
        let stored = open.doc.view(self.pane).goals.clone();
        let mut goals = Vec::with_capacity(selections.len());
        let mut moved = Vec::with_capacity(selections.len());
        for (index, selection) in selections.iter().enumerate() {
            let line = open.doc.rope().char_to_line(selection.head);
            let column = selection.head - open.doc.rope().line_to_char(line);
            let (offset, x) = self.locate(ctx, open, theme, &metrics, line, column);
            let goal = if stored.len() == selections.len() {
                stored[index]
            } else {
                x as usize
            };
            goals.push(goal);
            let map = open.map(self.pane);
            let current = map.row_of(line) + offset;
            let target = current.saturating_add_signed(rows);
            let head = if rows < 0 && current == 0 {
                0
            } else if target >= map.total() {
                open.doc.len()
            } else {
                let (mut line, mut offset) = map.line_at(target);
                if rows > 0 && offset >= open.text_rows(self.pane, line) {
                    let next = map.row_of(line) + map.rows(line);
                    if next < map.total() {
                        (line, offset) = map.line_at(next);
                    }
                }
                self.position_in_row(ctx, open, theme, &metrics, (line, offset), goal as f32)
            };
            moved.push(Selection::new(if extend { selection.anchor } else { head }, head));
        }
        let primary = selections.primary_index();
        open.doc
            .set_selections(self.pane, Selections::from_ranges(moved, primary));
        open.doc.view_mut(self.pane).goals = goals;
        self.reveal();
    }

    fn position_in_row(
        &self,
        ctx: &egui::Context,
        open: &mut OpenDocument,
        theme: &Theme,
        metrics: &Metrics,
        (line, row): (usize, usize),
        x: f32,
    ) -> usize {
        let (_, pieces) = Self::line_pieces(
            ctx,
            metrics,
            theme,
            open,
            line,
            Extent {
                rows: row..row + 1,
                scroll_x: x,
                width: 0.0,
            },
        );
        let start = open.doc.rope().line_to_char(line);
        let Some(piece) = pieces.first() else {
            return start;
        };
        let y = (row.saturating_sub(piece.first_row) as f32 + 0.5) * metrics.row_height;
        start + piece.column_at(pos2(x, y))
    }

    pub fn move_block(&mut self, doc: &mut Document, lines: isize, columns: isize, tab_width: usize) {
        let here = || {
            let head = doc.selections(self.pane).primary().head;
            let line = doc.rope().char_to_line(head);
            (line, text::visual_column(doc.rope(), head, tab_width))
        };
        let (from, to) = self.column_block.unwrap_or_else(|| (here(), here()));
        let last = doc.rope().len_lines() - 1;
        let target = (
            to.0.saturating_add_signed(lines).min(last),
            to.1.saturating_add_signed(columns),
        );
        doc.select_columns(self.pane, from, target, tab_width);
        self.reveal = true;
        self.column_block = Some((from, target));
    }

    fn handle_keyboard(
        &mut self,
        ui: &Ui,
        id: egui::Id,
        context: &EditorContext<'_>,
        metrics: &Metrics,
        output: &mut EditorOutput,
    ) {
        if !ui.memory(|m| m.has_focus(id)) {
            return;
        }
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            );
        });
        if !context.capture_keys {
            return;
        }
        let page = self.rows_visible.saturating_sub(1).max(1);
        let events = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| translate(e, page, metrics.wrap.is_some()))
                .collect::<Vec<_>>()
        });
        for event in events {
            if let EditorEvent::Preedit(text) = event {
                self.preedit = text;
            } else {
                self.preedit.clear();
                output.events.push(event);
            }
        }
    }
}
