use crate::ui::theme::Theme;
use bytepad_core::text::advance_column;
use bytepad_syntax::{Span, Style};
use eframe::{
    egui::{
        self, Color32, FontId, Galley, Pos2, Rect, Stroke, TextFormat, pos2,
        text::{ByteIndex, CCursor, LayoutJob, LayoutSection, TextWrapping},
    },
    epaint::text::{CharIndex, VariationCoords},
};
use std::{ops::Range, sync::Arc};

#[derive(Clone, Debug, PartialEq)]
pub struct Metrics {
    pub font: FontId,
    pub char_width: f32,
    pub row_height: f32,
    pub tab_width: usize,
    pub wrap: Option<usize>,
    pub show_control: bool,
}

impl Metrics {
    pub fn wrap_width(&self) -> f32 {
        self.wrap
            .map_or(f32::INFINITY, |columns| columns as f32 * self.char_width)
    }
}

pub struct Piece {
    pub first_row: usize,
    pub start: usize,
    pub len: usize,
    pub x: f32,
    pub galley: Arc<Galley>,
    map: Option<Vec<u32>>,
}

impl Piece {
    pub fn build(
        ctx: &egui::Context,
        metrics: &Metrics,
        theme: &Theme,
        content: &str,
        spans: &[Span],
        wrap: bool,
    ) -> Self {
        let mut builder = Builder::new(metrics, theme, content);
        let mut at = 0;
        for span in spans {
            let (start, end) = (span.start as usize, span.end as usize);
            if start < at
                || end > content.len()
                || !content.is_char_boundary(start)
                || !content.is_char_boundary(end)
            {
                continue;
            }
            builder.push(&content[at..start], Style::Default);
            builder.push(&content[start..end], span.style);
            at = end;
        }
        builder.push(&content[at..], Style::Default);
        let (mut job, map, len) = builder.finish();
        job.wrap = TextWrapping {
            max_width: if wrap {
                metrics.wrap_width()
            } else {
                f32::INFINITY
            },
            ..TextWrapping::default()
        };
        job.break_on_newline = false;
        Self {
            first_row: 0,
            start: 0,
            len,
            x: 0.0,
            galley: ctx.fonts_mut(|fonts| fonts.layout_job(job)),
            map,
        }
    }

    pub fn rows(&self) -> usize {
        self.galley.rows.len().max(1)
    }

    fn to_display(&self, column: usize) -> usize {
        let column = column.saturating_sub(self.start).min(self.len);
        self.map.as_ref().map_or(column, |map| map[column] as usize)
    }

    fn to_column(&self, display: usize) -> usize {
        let column = match &self.map {
            None => display,
            Some(map) => {
                let after = map.partition_point(|d| (*d as usize) < display);
                match after.checked_sub(1) {
                    Some(before) if after < map.len() => {
                        let (low, high) = (map[before] as usize, map[after] as usize);
                        if display - low < high - display {
                            before
                        } else {
                            after
                        }
                    }
                    _ => after,
                }
            }
        };
        self.start + column.min(self.len)
    }

    pub fn contains(&self, column: usize) -> bool {
        (self.start..=self.start + self.len).contains(&column)
    }

    pub fn caret(&self, column: usize) -> Rect {
        let cursor = CCursor::new(CharIndex(self.to_display(column)));
        self.galley
            .pos_from_cursor(cursor)
            .translate(egui::vec2(self.x, 0.0))
    }

    pub fn column_at(&self, position: Pos2) -> usize {
        let cursor = self
            .galley
            .cursor_from_pos(position.to_vec2() - egui::vec2(self.x, 0.0));
        self.to_column(cursor.index.0)
    }

    pub fn rects(&self, range: Range<usize>, row_height: f32) -> Vec<Rect> {
        if range.end < self.start || range.start > self.start + self.len {
            return Vec::new();
        }
        let (from, to) = (self.to_display(range.start), self.to_display(range.end));
        let mut out = Vec::new();
        let mut first = 0;
        for row in &self.galley.rows {
            let count = row.char_count_excluding_newline().0;
            let (a, b) = (from.max(first), to.min(first + count));
            if a < b {
                let x = |at: usize| self.x + row.pos.x + row.x_offset(CharIndex(at - first));
                let (left, right) = (x(a), x(b));
                out.push(Rect::from_min_max(
                    pos2(left.min(right), row.pos.y),
                    pos2(left.max(right), row.pos.y + row_height),
                ));
            }
            first += row.char_count_including_newline().0;
        }
        out
    }

    pub fn end(&self) -> Pos2 {
        let caret = self.caret(self.start + self.len);
        pos2(caret.left(), caret.top())
    }
}

struct Builder<'a> {
    metrics: &'a Metrics,
    theme: &'a Theme,
    job: LayoutJob,
    map: Option<Vec<u32>>,
    column: usize,
    display: u32,
    chars: usize,
}

impl<'a> Builder<'a> {
    fn new(metrics: &'a Metrics, theme: &'a Theme, content: &str) -> Self {
        let special = content.contains(char::is_control);
        Self {
            metrics,
            theme,
            job: LayoutJob::default(),
            map: special.then(Vec::new),
            column: 0,
            display: 0,
            chars: 0,
        }
    }

    fn push(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        let start = self.job.text.len();
        match &mut self.map {
            None => {
                self.chars += text.chars().count();
                self.job.text.push_str(text);
            }
            Some(map) => {
                for c in text.chars() {
                    map.push(self.display);
                    self.chars += 1;
                    let next = advance_column(self.column, c, self.metrics.tab_width);
                    if c == '\t' {
                        let width = next - self.column;
                        self.job.text.extend(std::iter::repeat_n(' ', width));
                        self.display += width as u32;
                    } else {
                        self.job.text.push(visible(c, self.metrics.show_control));
                        self.display += 1;
                    }
                    self.column = next;
                }
            }
        }
        let format = format(self.metrics, self.theme, style);
        self.job.sections.push(LayoutSection {
            leading_space: 0.0,
            wrap_indent: 0.0,
            byte_range: ByteIndex(start)..ByteIndex(self.job.text.len()),
            format,
        });
    }

    fn finish(mut self) -> (LayoutJob, Option<Vec<u32>>, usize) {
        if let Some(map) = &mut self.map {
            map.push(self.display);
        }
        if self.job.sections.is_empty() {
            self.job.sections.push(LayoutSection {
                leading_space: 0.0,
                wrap_indent: 0.0,
                byte_range: ByteIndex(0)..ByteIndex(0),
                format: format(self.metrics, self.theme, Style::Default),
            });
        }
        (self.job, self.map, self.chars)
    }
}

fn visible(c: char, show: bool) -> char {
    if !c.is_control() {
        return c;
    }
    match (show, c as u32) {
        (true, code @ 0..0x20) => char::from_u32(0x2400 + code).unwrap_or('\u{FFFD}'),
        (true, 0x7F) => '\u{2421}',
        (true, _) => '\u{FFFD}',
        (false, _) => ' ',
    }
}

pub fn format(metrics: &Metrics, theme: &Theme, style: Style) -> TextFormat {
    let token = theme.token(style);
    TextFormat {
        font_id: metrics.font.clone(),
        line_height: Some(metrics.row_height),
        color: token.color,
        background: token.background,
        italics: token.italic,
        coords: if token.bold {
            VariationCoords::new([("wght", 700.0)])
        } else {
            VariationCoords::default()
        },
        underline: if token.underline {
            Stroke::new(1.0, token.color)
        } else {
            Stroke::NONE
        },
        valign: egui::Align::Center,
        ..TextFormat::default()
    }
}

pub fn dim(color: Color32, amount: f32) -> Color32 {
    color.gamma_multiply(amount)
}
