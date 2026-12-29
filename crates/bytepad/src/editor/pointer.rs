use super::{
    OpenDocument,
    scroll::{max_scroll, scroll_thumb},
    view::{EditorOutput, EditorView, Gutter, LINKS, Line, MARGIN_WIDTH, Scene, TEXT_PADDING},
};
use crate::settings::Settings;
use bytepad_core::{
    document::{Document, Pane},
    selection::{Selection, Selections},
    text,
};
use eframe::egui::{self, CursorIcon, PointerButton, Pos2, Ui, Vec2, pos2, vec2};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Grain {
    Char,
    Word,
    Line,
}

#[derive(Clone)]
pub(super) enum Drag {
    Select {
        origin: Range<usize>,
        grain: Grain,
        keep: Vec<Selection>,
    },
    Column {
        from: (usize, usize),
    },
    Scroll {
        grab: f32,
    },
    ScrollX {
        grab: f32,
    },
}

impl EditorView {
    pub(super) fn handle_pointer(
        &mut self,
        ui: &Ui,
        scene: &Scene<'_>,
        open: &mut OpenDocument,
        lines: &[Line],
        output: &mut EditorOutput,
    ) {
        let Scene {
            settings,
            metrics,
            rect,
            text_rect,
            origin,
            ..
        } = *scene;
        let Gutter {
            fold_x, margin_x, ..
        } = scene.gutter;
        let response = &output.response.clone();
        let pane = self.pane;
        let hit = |position: Pos2| -> Option<(usize, usize)> {
            let line = lines
                .iter()
                .rev()
                .find(|l| position.y >= l.top)
                .or(lines.first())?;
            let local = pos2(position.x - origin, position.y - line.top);
            let row = (local.y / metrics.row_height).max(0.0) as usize;
            let piece = line
                .pieces
                .iter()
                .rev()
                .find(|p| p.first_row <= row)
                .or(line.pieces.first())?;
            let inside = pos2(
                local.x,
                local.y - piece.first_row as f32 * metrics.row_height,
            );
            Some((line.index, line.start + piece.column_at(inside)))
        };
        let Some(pointer) = response.interact_pointer_pos().or(response.hover_pos()) else {
            self.drag = None;
            return;
        };
        let in_text = pointer.x >= text_rect.left() - TEXT_PADDING && pointer.x < text_rect.right();
        let modifiers = ui.input(|i| i.modifiers);
        let link = || {
            if !settings.clickable_links {
                return None;
            }
            let (line, at) = hit(pointer)?;
            let line = lines.iter().find(|l| l.index == line)?;
            let byte = line
                .content
                .char_indices()
                .nth(at - line.start)
                .map(|(b, _)| b)?;
            LINKS
                .find_iter(&line.content)
                .find(|m| (m.start()..m.end()).contains(&byte))
                .map(|m| m.as_str().to_owned())
        };
        if response.hovered() {
            let cursor = if !in_text {
                CursorIcon::Default
            } else if modifiers.command && link().is_some() {
                CursorIcon::PointingHand
            } else {
                CursorIcon::Text
            };
            ui.ctx().set_cursor_icon(cursor);
        }
        let pressed = response.contains_pointer() && ui.input(|i| i.pointer.primary_pressed());
        if pressed {
            ui.memory_mut(|m| m.request_focus(response.id));
            let count = ui.input(|i| {
                if i.pointer.button_triple_clicked(PointerButton::Primary) {
                    3
                } else if i.pointer.button_double_clicked(PointerButton::Primary) {
                    2
                } else {
                    1
                }
            });
            if pointer.x >= text_rect.right() {
                let (_, thumb) = scroll_thumb(scene, open, pane);
                let grab = if thumb.y_range().contains(pointer.y) {
                    pointer.y - thumb.top()
                } else {
                    thumb.height() / 2.0
                };
                self.drag = Some(Drag::Scroll { grab });
            } else if self
                .horizontal_track(scene)
                .is_some_and(|t| t.contains(pointer))
            {
                let thumb = self.horizontal_thumb(scene, open);
                let grab = if thumb.x_range().contains(pointer.x) {
                    pointer.x - thumb.left()
                } else {
                    thumb.width() / 2.0
                };
                self.drag = Some(Drag::ScrollX { grab });
            } else if let Some((line, at)) = hit(pointer) {
                if in_text {
                    if count == 1 && modifiers.command && link().is_some() {
                        output.link = link();
                    } else {
                        self.press_text(open, (line, at), count, modifiers, settings);
                    }
                } else if settings.show_folding && pointer.x >= fold_x {
                    if open.syntax.is_fold_header(open.doc.rope(), line) {
                        open.toggle_fold(pane, line);
                    }
                } else if settings.show_bookmarks && pointer.x < margin_x + MARGIN_WIDTH {
                    open.doc.toggle_bookmark(line);
                } else {
                    let start = open.doc.rope().line_to_char(line);
                    self.press_text(open, (line, start), 3, modifiers, settings);
                }
            }
            self.blink_from = ui.input(|i| i.time);
        }
        if response.secondary_clicked()
            && in_text
            && let Some((_, at)) = hit(pointer)
        {
            ui.memory_mut(|m| m.request_focus(response.id));
            let inside = open
                .doc
                .selections(pane)
                .iter()
                .any(|s| !s.is_empty() && s.range().contains(&at));
            if !inside {
                open.doc.set_caret(pane, at);
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.drag = None;
            return;
        }
        if pressed || !response.dragged() && self.drag.is_none() {
            return;
        }
        let moved = ui.input(|i| i.pointer.delta() != Vec2::ZERO);
        match self.drag.clone() {
            Some(Drag::Scroll { grab }) => {
                let (track, thumb) = scroll_thumb(scene, open, pane);
                let room = (track.height() - thumb.height()).max(1.0);
                let fraction = ((pointer.y - grab - track.top()) / room).clamp(0.0, 1.0);
                let limit = max_scroll(scene, open, pane);
                open.doc.view_mut(pane).scroll.1 = f64::from(fraction) * limit;
                output.scrolled = true;
                ui.ctx().request_repaint();
            }
            Some(Drag::ScrollX { grab }) => {
                let thumb = self.horizontal_thumb(scene, open);
                let room = (text_rect.width() - thumb.width()).max(1.0);
                let fraction = ((pointer.x - grab - text_rect.left()) / room).clamp(0.0, 1.0);
                open.doc.view_mut(pane).scroll.0 =
                    fraction * (self.content_width + 40.0 - text_rect.width()).max(0.0);
                output.scrolled = true;
                ui.ctx().request_repaint();
            }
            Some(drag) => {
                let outside = if pointer.y < rect.top() {
                    pointer.y - rect.top()
                } else if pointer.y > rect.bottom() {
                    pointer.y - rect.bottom()
                } else {
                    0.0
                };
                if outside != 0.0 {
                    open.doc.view_mut(pane).scroll.1 +=
                        f64::from(outside / metrics.row_height * 0.25);
                    ui.ctx().request_repaint();
                }
                if moved || outside != 0.0 {
                    let clamped = pointer.clamp(rect.min, rect.max - vec2(0.0, 1.0));
                    if let Some((line, at)) = hit(clamped) {
                        self.drag_text(scene, open, &drag, line, at, clamped.x - origin);
                    }
                }
            }
            None => {}
        }
    }

    fn press_text(
        &mut self,
        open: &mut OpenDocument,
        (line, at): (usize, usize),
        count: usize,
        modifiers: egui::Modifiers,
        settings: &Settings,
    ) {
        let pane = self.pane;
        self.column_block = None;
        let doc = &mut open.doc;
        if modifiers.alt && !modifiers.command {
            let column =
                text::visual_column(doc.rope(), at, settings.indent_for(&doc.language).width);
            self.drag = Some(Drag::Column {
                from: (line, column),
            });
            doc.set_caret(pane, at);
            return;
        }
        let grain = [Grain::Char, Grain::Word, Grain::Line][count.clamp(1, 3) - 1];
        let unit = unit_at(doc, at, grain, &settings.word_chars);
        if modifiers.shift {
            let anchor = doc.selections(pane).primary().anchor;
            doc.select(pane, anchor, at);
            self.drag = Some(Drag::Select {
                origin: anchor..anchor,
                grain: Grain::Char,
                keep: Vec::new(),
            });
            return;
        }
        let keep: Vec<Selection> = if modifiers.command && count == 1 {
            doc.selections(pane).iter().copied().collect()
        } else {
            Vec::new()
        };
        self.drag = Some(Drag::Select {
            origin: unit.clone(),
            grain,
            keep: keep.clone(),
        });
        set_with_kept(doc, pane, keep, Selection::new(unit.start, unit.end));
    }

    fn drag_text(
        &mut self,
        scene: &Scene<'_>,
        open: &mut OpenDocument,
        drag: &Drag,
        line: usize,
        at: usize,
        x: f32,
    ) {
        let Scene {
            metrics, settings, ..
        } = *scene;
        let doc = &mut open.doc;
        match drag {
            Drag::Select {
                origin,
                grain,
                keep,
            } => {
                let unit = unit_at(doc, at, *grain, &settings.word_chars);
                let selection = if unit.start < origin.start {
                    Selection::new(origin.end, unit.start)
                } else {
                    Selection::new(origin.start, unit.end.max(origin.end))
                };
                set_with_kept(doc, self.pane, keep.clone(), selection);
            }
            Drag::Column { from } => {
                let column = (x / metrics.char_width).round().max(0.0) as usize;
                doc.select_columns(self.pane, *from, (line, column), metrics.tab_width);
                self.column_block = Some((*from, (line, column)));
            }
            _ => {}
        }
    }
}

fn unit_at(doc: &Document, at: usize, grain: Grain, word_chars: &str) -> Range<usize> {
    match grain {
        Grain::Char => at..at,
        Grain::Word => text::word_at(doc.rope(), at, word_chars),
        Grain::Line => {
            let line = doc.rope().char_to_line(at);
            doc.rope().line_to_char(line)..text::line_start(doc.rope(), line + 1)
        }
    }
}

fn set_with_kept(doc: &mut Document, pane: Pane, mut keep: Vec<Selection>, selection: Selection) {
    keep.push(selection);
    let primary = keep.len() - 1;
    doc.set_selections(pane, Selections::from_ranges(keep, primary));
}
