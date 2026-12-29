use super::App;
use crate::{
    editor::input::EditorEvent,
    settings::{Completion, DeleteStep, Step},
    ui::theme,
};
use bytepad_core::{
    edit::Motion,
    selection::Selections,
    text::{self, CharClass, classify},
    transaction::Transaction,
};
use eframe::egui::{
    self, Align2, CornerRadius, FontFamily, FontId, Frame, Margin, Order, RichText, Stroke, vec2,
};
use std::{collections::BTreeSet, path::PathBuf};

const LIMIT: usize = 200;
const SCAN_LINES: usize = 20_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Both,
    Words,
    Functions,
    Paths,
}

pub struct Popup {
    pub items: Vec<String>,
    pub selected: usize,
    pub start: usize,
    pub source: Source,
    pub plugin_list: Option<i32>,
}

pub struct Hint {
    pub signatures: Vec<String>,
    pub index: usize,
    pub argument: usize,
}

impl App {
    fn caret_prefix(&self, source: Source) -> Option<(usize, String)> {
        let open = self.current()?;
        let doc = &open.doc;
        let selections = doc.selections(self.focused);
        if !selections.is_empty() {
            return None;
        }
        let head = selections.primary().head;
        let line = doc.rope().line_to_char(doc.rope().char_to_line(head));
        let from = line.max(head.saturating_sub(1000));
        let before: Vec<char> = doc.rope().slice(from..head).chars().collect();
        let count = if source == Source::Paths {
            before
                .iter()
                .rev()
                .take_while(|c| !"\"'`<>|*?=(,;".contains(**c))
                .count()
        } else {
            before
                .iter()
                .rev()
                .take_while(|c| classify(**c, &self.settings.word_chars) == CharClass::Word)
                .count()
        };
        let prefix: String = before[before.len() - count..].iter().collect();
        let trimmed = prefix.trim_start();
        let skipped = prefix.chars().count() - trimmed.chars().count();
        Some((head - count + skipped, trimmed.to_owned()))
    }

    pub fn complete(&mut self, source: Source) {
        self.completion = self.build_completion(source, true);
        if self.completion.as_ref().is_some_and(|p| p.items.len() == 1) {
            self.accept_completion();
        }
    }

    fn build_completion(&self, source: Source, manual: bool) -> Option<Popup> {
        let (start, prefix) = self.caret_prefix(source)?;
        if !manual && prefix.chars().count() < self.settings.completion_min_chars.max(1) {
            return None;
        }
        if self.settings.completion_ignore_numbers
            && prefix.starts_with(|c: char| c.is_ascii_digit())
        {
            return None;
        }
        let (start, items) = if source == Source::Paths {
            let (directory, name) = match prefix.rfind(['/', '\\']) {
                Some(at) => (&prefix[..=at], &prefix[at + 1..]),
                None => ("", prefix.as_str()),
            };
            let skipped = prefix.chars().count() - name.chars().count();
            (start + skipped, self.path_items(directory, name))
        } else {
            (start, self.word_items(source, &prefix, start))
        };
        (!items.is_empty()).then_some(Popup {
            items,
            selected: 0,
            start,
            source,
            plugin_list: None,
        })
    }

    fn path_items(&self, directory: &str, name: &str) -> Vec<String> {
        let mut root = match directory.strip_prefix("~/") {
            Some(rest) => std::env::home_dir().unwrap_or_default().join(rest),
            None => PathBuf::from(directory),
        };
        if root.is_relative() {
            root = self.directory().unwrap_or_default().join(root);
        }
        let Ok(entries) = std::fs::read_dir(root) else {
            return Vec::new();
        };
        let wanted = name.to_lowercase();
        let mut items: Vec<String> = entries
            .flatten()
            .filter_map(|entry| {
                let mut file = entry.file_name().into_string().ok()?;
                if !file.to_lowercase().starts_with(&wanted)
                    || file.starts_with('.') && name.is_empty()
                {
                    return None;
                }
                if entry.path().is_dir() {
                    file.push('/');
                }
                Some(file)
            })
            .collect();
        items.sort();
        items.truncate(LIMIT);
        items
    }

    fn word_items(&self, source: Source, prefix: &str, start: usize) -> Vec<String> {
        let Some(open) = self.current() else {
            return Vec::new();
        };
        let folded = prefix.to_lowercase();
        let matches = |word: &str| {
            word.len() > prefix.len()
                && word
                    .get(..prefix.len())
                    .is_some_and(|head| head.to_lowercase() == folded)
                || prefix.is_empty() && !word.is_empty()
        };
        let mut found: BTreeSet<(bool, String, String)> = BTreeSet::new();
        let mut add = |word: &str| {
            if matches(word) {
                found.insert((
                    !word.starts_with(prefix),
                    word.to_lowercase(),
                    word.to_owned(),
                ));
            }
        };
        if source != Source::Words
            && let Some(language) = open.language()
        {
            for word in language.completion_words() {
                add(word);
            }
        }
        if source != Source::Functions {
            let rope = open.doc.rope();
            let caret = rope.char_to_line(start);
            let lines =
                caret.saturating_sub(SCAN_LINES)..(caret + SCAN_LINES).min(rope.len_lines());
            for line in lines {
                let slice = rope.line(line);
                if slice.len_chars() > 2000 {
                    continue;
                }
                let content = slice.to_string();
                let offset = rope.line_to_char(line);
                let words = content
                    .split(|c: char| classify(c, &self.settings.word_chars) != CharClass::Word);
                for word in words.filter(|w| w.len() > 1) {
                    let own = line == caret && {
                        let byte = word.as_ptr() as usize - content.as_ptr() as usize;
                        offset + content[..byte].chars().count() == start
                    };
                    if !own {
                        add(word);
                    }
                }
            }
        }
        found
            .into_iter()
            .take(LIMIT)
            .map(|(_, _, word)| word)
            .collect()
    }

    pub fn accept_completion(&mut self) {
        let Some(popup) = self.completion.take() else {
            return;
        };
        let Some(item) = popup.items.get(popup.selected).cloned() else {
            return;
        };
        if let Some(list) = popup.plugin_list {
            self.notify(crate::plugins::Notice::ListChosen(list, item));
            return;
        }
        let again = popup.source == Source::Paths && item.ends_with('/');
        self.edit(|doc, pane| {
            let head = doc.selections(pane).primary().head;
            let start = popup.start.min(head);
            let tx = Transaction::replace(doc.rope(), start, head, &item);
            let caret = Selections::caret(start + item.chars().count());
            doc.apply(
                pane,
                tx,
                Some(caret),
                bytepad_core::history::EditKind::Other,
            )
        });
        if again {
            self.completion = self.build_completion(Source::Paths, true);
        }
    }

    pub fn after_typing(&mut self, typed: &str) {
        self.notify(crate::plugins::Notice::Typed(
            typed.chars().last().unwrap_or(' '),
        ));
        if self.settings.parameter_hints && (typed.contains(['(', ',', ')']) || self.hint.is_some())
        {
            self.show_hint();
        }
        if self
            .current()
            .is_some_and(|d| d.doc.selections(self.focused).is_multiple())
        {
            self.completion = None;
            return;
        }
        if let Some(popup) = &self.completion {
            self.completion = self.build_completion(popup.source, true);
            return;
        }
        let last_is_word = typed
            .chars()
            .last()
            .is_some_and(|c| classify(c, &self.settings.word_chars) == CharClass::Word);
        let source = match self.settings.completion {
            Completion::Off => return,
            Completion::Functions => Source::Functions,
            Completion::Words => Source::Words,
            Completion::Both => Source::Both,
        };
        if last_is_word {
            self.completion = self.build_completion(source, false);
        }
    }

    pub fn after_deletion(&mut self) {
        if let Some(popup) = &self.completion {
            self.completion = self.build_completion(popup.source, true).filter(|_| {
                self.caret_prefix(Source::Both)
                    .is_some_and(|(_, p)| !p.is_empty())
            });
        }
        if self.hint.is_some() {
            self.show_hint();
        }
    }

    pub fn after_caret_move(&mut self) {
        self.completion = None;
        if self.hint.is_some() {
            self.show_hint();
        }
    }

    pub fn show_hint(&mut self) {
        let index = self.hint.as_ref().map_or(0, |h| h.index);
        self.hint = self.build_hint(index);
    }

    fn build_hint(&self, index: usize) -> Option<Hint> {
        let open = self.current()?;
        let rope = open.doc.rope();
        let head = open.doc.selections(self.focused).primary().head;
        let mut depth = 0usize;
        let mut argument = 0;
        let mut chars = rope.chars_at(head);
        let mut at = head;
        while at > head.saturating_sub(4000) {
            let c = chars.prev()?;
            at -= 1;
            match c {
                ')' | ']' | '}' => depth += 1,
                '(' if depth == 0 => {
                    let name = text::word_at(rope, at, "");
                    if name.end != at || name.is_empty() {
                        return None;
                    }
                    let signatures = open
                        .language()?
                        .signatures(&rope.slice(name.clone()).to_string())
                        .to_vec();
                    return (!signatures.is_empty()).then(|| Hint {
                        index: index.min(signatures.len() - 1),
                        signatures,
                        argument,
                    });
                }
                '(' | '[' | '{' => depth = depth.checked_sub(1)?,
                ',' if depth == 0 => argument += 1,
                ';' if depth == 0 => return None,
                _ => {}
            }
        }
        None
    }
}

pub fn intercept(app: &mut App, ctx: &egui::Context, event: &EditorEvent) -> bool {
    if app.completion.is_none() {
        if let (
            Some(hint),
            EditorEvent::Step(Step::Move {
                motion: motion @ (Motion::Up | Motion::Down),
                extend: false,
            }),
        ) = (&mut app.hint, event)
            && hint.signatures.len() > 1
        {
            let count = hint.signatures.len();
            hint.index = (hint.index
                + if *motion == Motion::Down {
                    1
                } else {
                    count - 1
                })
                % count;
            return true;
        }
        return false;
    }
    let Some(popup) = &mut app.completion else {
        return false;
    };
    let count = popup.items.len();
    match event {
        EditorEvent::VisualMove {
            rows,
            extend: false,
        } => {
            let step = if *rows > 0 { 1 } else { count - 1 };
            popup.selected = (popup.selected + step) % count;
        }
        EditorEvent::Step(Step::Move {
            motion,
            extend: false,
        }) => match motion {
            Motion::Up => popup.selected = (popup.selected + count - 1) % count,
            Motion::Down => popup.selected = (popup.selected + 1) % count,
            Motion::PageUp => popup.selected = popup.selected.saturating_sub(8),
            Motion::PageDown => popup.selected = (popup.selected + 8).min(count - 1),
            _ => return false,
        },
        EditorEvent::Step(Step::NewLine | Step::Tab { back: false }) => app.accept_completion(),
        EditorEvent::Escape => app.completion = None,
        EditorEvent::Step(Step::Type(_) | Step::Delete(DeleteStep::Backward)) => return false,
        _ => {
            app.completion = None;
            return false;
        }
    }
    ctx.request_repaint();
    true
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(caret) = app.pane().view.caret_rect else {
        return;
    };
    let theme = app.theme.clone();
    let font = FontId::new(
        app.settings.editor_font_size().clamp(11.0, 18.0),
        FontFamily::Monospace,
    );
    let frame = Frame::new()
        .fill(theme.raised)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .shadow(ctx.global_style().visuals.popup_shadow)
        .inner_margin(Margin::same(5));
    if let Some(hint) = &app.hint {
        egui::Area::new(egui::Id::unique("hint"))
            .order(Order::Tooltip)
            .fixed_pos(caret.left_top() - vec2(0.0, 6.0))
            .pivot(Align2::LEFT_BOTTOM)
            .constrain(true)
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if hint.signatures.len() > 1 {
                            let label = format!("{}/{}  ", hint.index + 1, hint.signatures.len());
                            ui.label(RichText::new(label).font(font.clone()).color(theme.muted));
                        }
                        for (text, active) in
                            signature_parts(&hint.signatures[hint.index], hint.argument)
                        {
                            let color = if active { theme.accent } else { theme.text };
                            ui.label(RichText::new(text).font(font.clone()).color(color));
                        }
                    });
                });
            });
    }
    let Some(popup) = &app.completion else { return };
    let row = font.size * 1.6;
    let mut clicked = None;
    let longest = popup
        .items
        .iter()
        .map(|i| i.chars().count())
        .max()
        .unwrap_or(0)
        .clamp(16, 48);
    let width = longest as f32 * font.size * 0.62 + 24.0;
    egui::Area::new(egui::Id::unique("completion"))
        .order(Order::Tooltip)
        .fixed_pos(caret.left_bottom() + vec2(0.0, 4.0))
        .constrain(true)
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.0;
                let shown = 9.0f32.min(popup.items.len() as f32);
                let target = (popup.selected as f32 - 4.0)
                    .clamp(0.0, (popup.items.len() as f32 - shown).max(0.0))
                    * row;
                egui::ScrollArea::vertical()
                    .max_height(shown * row)
                    .vertical_scroll_offset(target)
                    .show_rows(ui, row, popup.items.len(), |ui, range| {
                        for index in range {
                            let (rect, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), row),
                                egui::Sense::click(),
                            );
                            if index == popup.selected {
                                ui.painter().rect_filled(
                                    rect,
                                    theme::RADIUS_SMALL,
                                    theme.accent.gamma_multiply(0.22),
                                );
                            } else if response.hovered() {
                                ui.painter()
                                    .rect_filled(rect, theme::RADIUS_SMALL, theme.hover());
                            }
                            ui.painter().with_clip_rect(rect).text(
                                rect.left_center() + vec2(8.0, 0.0),
                                Align2::LEFT_CENTER,
                                &popup.items[index],
                                font.clone(),
                                theme.text,
                            );
                            if response.clicked() {
                                clicked = Some(index);
                            }
                        }
                    });
            });
        });
    if let Some(index) = clicked {
        if let Some(popup) = &mut app.completion {
            popup.selected = index;
        }
        app.accept_completion();
        app.focus_editor = true;
    }
}

fn signature_parts(signature: &str, argument: usize) -> Vec<(&str, bool)> {
    let Some(open) = signature.find('(') else {
        return vec![(signature, false)];
    };
    let mut depth = 0;
    let mut index = 0;
    let mut start = open + 1;
    for (at, c) in signature.char_indices().skip_while(|(at, _)| *at <= open) {
        let last = c == ')' && depth == 0;
        if (c == ',' && depth == 0) || last {
            if index == argument {
                return vec![
                    (&signature[..start], false),
                    (&signature[start..at], true),
                    (&signature[at..], false),
                ];
            }
            if last {
                break;
            }
            index += 1;
            start = at + 1;
        }
        match c {
            '(' | '[' | '<' | '{' => depth += 1,
            ')' | ']' | '>' | '}' => depth -= 1,
            _ => {}
        }
    }
    vec![(signature, false)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_the_active_argument() {
        assert_eq!(
            signature_parts("f(a, g(x, y), c)", 1),
            [("f(a,", false), (" g(x, y)", true), (", c)", false)]
        );
        assert_eq!(signature_parts("f()", 3), [("f()", false)]);
    }
}
