use crate::{
    document::{Document, Pane},
    history::EditKind,
    lines::{CaseOp, LineOp},
    selection::{Selection, Selections},
    text::{self, CharClass},
    transaction::{Bias, Transaction},
};
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Indent {
    pub width: usize,
    pub use_spaces: bool,
}

impl Default for Indent {
    fn default() -> Self {
        Self {
            width: 4,
            use_spaces: true,
        }
    }
}

impl Indent {
    fn unit(self) -> String {
        if self.use_spaces {
            " ".repeat(self.width)
        } else {
            "\t".into()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    PageUp,
    PageDown,
    DocumentStart,
    DocumentEnd,
    ParagraphUp,
    ParagraphDown,
}

pub struct MotionContext<'a> {
    pub extend: bool,
    pub page: usize,
    pub tab_width: usize,
    pub word_chars: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Deletion {
    Backward,
    Forward,
    WordBackward,
    WordForward,
    ToLineStart,
    ToLineEnd,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CommentAction {
    Toggle,
    Add,
    Remove,
}

impl Document {
    pub fn move_carets(&mut self, pane: Pane, motion: Motion, context: &MotionContext<'_>) {
        let rope = self.rope();
        let width = context.tab_width;
        let is_vertical = matches!(
            motion,
            Motion::Up | Motion::Down | Motion::PageUp | Motion::PageDown
        );
        let current = self.selections(pane);
        let goals = match &self.view(pane).goals {
            goals if goals.len() == current.len() => goals.clone(),
            _ if is_vertical => current
                .iter()
                .map(|s| text::visual_column(rope, s.head, width))
                .collect(),
            _ => Vec::new(),
        };
        let vertical = |head: usize, column: usize, delta: isize| {
            let line = rope.char_to_line(head);
            let target = line.saturating_add_signed(delta);
            if target >= rope.len_lines() {
                return rope.len_chars();
            }
            if target == line {
                return if delta < 0 { 0 } else { head };
            }
            text::position_at_column(rope, target, column, width)
        };
        let blank = |line: usize| text::line_text(rope, line).trim().is_empty();
        let mut goal = goals.iter().copied();
        let moved = current.transform(|s| {
            let head = s.head;
            let column = goal.next().unwrap_or(0);
            if !context.extend && !s.is_empty() {
                match motion {
                    Motion::Left => return Selection::caret(s.start()),
                    Motion::Right => return Selection::caret(s.end()),
                    _ => {}
                }
            }
            let line = rope.char_to_line(head);
            let target = match motion {
                Motion::Left => text::prev_grapheme(rope, head),
                Motion::Right => text::next_grapheme(rope, head),
                Motion::WordLeft => text::prev_word(rope, head, context.word_chars),
                Motion::WordRight => text::next_word(rope, head, context.word_chars),
                Motion::Up => vertical(head, column, -1),
                Motion::Down => vertical(head, column, 1),
                Motion::PageUp => vertical(head, column, -(context.page as isize)),
                Motion::PageDown => vertical(head, column, context.page as isize),
                Motion::LineStart => {
                    let start = text::line_start(rope, line);
                    let content = text::line_text(rope, line);
                    let first = start + text::indentation(&content).chars().count();
                    if head == first { start } else { first }
                }
                Motion::LineEnd => text::line_end(rope, line),
                Motion::DocumentStart => 0,
                Motion::DocumentEnd => rope.len_chars(),
                Motion::ParagraphUp => {
                    let mut at = line.saturating_sub(1);
                    while at > 0 && (blank(at) || !blank(at - 1)) {
                        at -= 1;
                    }
                    text::line_start(rope, at)
                }
                Motion::ParagraphDown => {
                    let last = rope.len_lines() - 1;
                    let mut at = (line + 1).min(last);
                    while at < last && (blank(at) || !blank(at - 1)) {
                        at += 1;
                    }
                    if at == last {
                        rope.len_chars()
                    } else {
                        text::line_start(rope, at)
                    }
                }
            };
            Selection::new(if context.extend { s.anchor } else { target }, target)
        });
        self.set_selections(pane, moved);
        if is_vertical {
            self.view_mut(pane).goals = goals;
        }
    }

    fn replace_each(
        &mut self,
        pane: Pane,
        kind: EditKind,
        mut edit: impl FnMut(&ropey::Rope, usize, &Selection) -> (Range<usize>, String, usize),
    ) -> bool {
        let rope = self.rope();
        let mut edits = Vec::new();
        let mut carets = Vec::new();
        for (index, selection) in self.selections(pane).iter().enumerate() {
            let (range, new, caret) = edit(rope, index, selection);
            carets.push((range.start, caret));
            edits.push((range.start, range.end, new));
        }
        let primary = self.selections(pane).primary_index();
        let tx = Transaction::replace_all(rope, edits);
        let after = carets
            .into_iter()
            .map(|(start, caret)| Selection::caret(tx.map(start, Bias::Before) + caret))
            .collect();
        self.apply(
            pane,
            tx,
            Some(Selections::from_ranges(after, primary)),
            kind,
        )
    }

    pub fn insert(&mut self, pane: Pane, new: &str) -> bool {
        let single = new.chars().nth(1).is_none();
        let kind = if single {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        self.insert_as(pane, new, kind)
    }

    fn insert_as(&mut self, pane: Pane, new: &str, kind: EditKind) -> bool {
        let len = new.chars().count();
        self.replace_each(pane, kind, |_, _, s| (s.range(), new.to_owned(), len))
    }

    pub fn paste(&mut self, pane: Pane, new: &str) -> bool {
        let count = self.selections(pane).len();
        let new = self.eol.convert(new);
        let lines: Vec<&str> = new.split(self.eol.as_str()).collect();
        if count > 1 && lines.len() == count {
            return self.replace_each(pane, EditKind::Other, |_, index, s| {
                let line = lines[index];
                (s.range(), line.to_owned(), line.chars().count())
            });
        }
        self.insert_as(pane, &new, EditKind::Other)
    }

    pub fn overtype(&mut self, pane: Pane, new: &str) -> bool {
        let len = new.chars().count();
        self.replace_each(pane, EditKind::Typing, |rope, _, s| {
            let mut range = s.range();
            if range.is_empty() {
                let end = text::line_end(rope, rope.char_to_line(range.start));
                range.end = text::next_grapheme(rope, range.start).min(end);
            }
            (range, new.to_owned(), len)
        })
    }

    pub fn new_line(&mut self, pane: Pane, auto_indent: bool, indent: Indent) -> bool {
        let eol = self.eol.as_str();
        self.replace_each(pane, EditKind::Typing, |rope, _, s| {
            let start = s.start();
            let line = rope.char_to_line(start);
            let before = rope.slice(rope.line_to_char(line)..start).to_string();
            if !auto_indent {
                return (s.range(), eol.to_owned(), eol.len());
            }
            let base = text::indentation(&before);
            let opens = before.trim_end().chars().last();
            let next = rope.get_char(s.end());
            let deeper = matches!(opens, Some('{' | '[' | '(' | ':'));
            let mut new = format!("{eol}{base}");
            if deeper {
                new.push_str(&indent.unit());
            }
            let caret = new.chars().count();
            let closes = matches!(
                (opens, next),
                (Some('{'), Some('}')) | (Some('['), Some(']')) | (Some('('), Some(')'))
            );
            if closes {
                new.push_str(eol);
                new.push_str(base);
            }
            (s.range(), new, caret)
        })
    }

    pub fn type_pair(&mut self, pane: Pane, open: char, close: char) -> bool {
        if self.selections(pane).is_empty() {
            return self.replace_each(pane, EditKind::Other, |_, _, s| {
                (s.range(), format!("{open}{close}"), 1)
            });
        }
        let rope = self.rope();
        let selections = self.selections(pane).clone();
        let edits = selections.iter().flat_map(|s| {
            [
                (s.start(), s.start(), open.to_string()),
                (s.end(), s.end(), close.to_string()),
            ]
        });
        let tx = Transaction::replace_all(rope, edits);
        let after = selections.transform(|s| {
            let start = tx.map(s.start(), Bias::After);
            let end = tx.map(s.end(), Bias::Before);
            if s.head < s.anchor {
                Selection::new(end, start)
            } else {
                Selection::new(start, end)
            }
        });
        self.apply(pane, tx, Some(after), EditKind::Other)
    }

    pub fn delete(&mut self, pane: Pane, deletion: Deletion, word_chars: &str) -> bool {
        self.replace_each(pane, EditKind::Deleting, |rope, _, s| {
            if !s.is_empty() {
                return (s.range(), String::new(), 0);
            }
            let head = s.head;
            let line = rope.char_to_line(head);
            let range = match deletion {
                Deletion::Backward => text::prev_grapheme(rope, head)..head,
                Deletion::Forward => head..text::next_grapheme(rope, head),
                Deletion::WordBackward => text::prev_word(rope, head, word_chars)..head,
                Deletion::WordForward => head..text::next_word(rope, head, word_chars),
                Deletion::ToLineStart => text::line_start(rope, line)..head,
                Deletion::ToLineEnd => head..text::line_end(rope, line),
            };
            (range, String::new(), 0)
        })
    }

    pub fn delete_pair(&mut self, pane: Pane) -> bool {
        self.replace_each(pane, EditKind::Other, |rope, _, s| {
            let head = s.head;
            (
                head.saturating_sub(1)..(head + 1).min(rope.len_chars()),
                String::new(),
                0,
            )
        })
    }

    pub fn delete_selection(&mut self, pane: Pane) -> bool {
        !self.selections(pane).is_empty()
            && self.replace_each(pane, EditKind::Other, |_, _, s| {
                (s.range(), String::new(), 0)
            })
    }

    pub fn selected_line_range(&self, pane: Pane) -> Range<usize> {
        let selections = self.selections(pane);
        let start = selections.iter().map(Selection::start).min().unwrap_or(0);
        let last = selections
            .iter()
            .max_by_key(|s| s.end())
            .copied()
            .unwrap_or_default();
        self.line_span(&Selection::new(start, last.end()))
    }

    fn line_span(&self, selection: &Selection) -> Range<usize> {
        let rope = self.rope();
        let first = rope.char_to_line(selection.start());
        let mut last = rope.char_to_line(selection.end());
        if last > first && rope.line_to_char(last) == selection.end() {
            last -= 1;
        }
        first..last + 1
    }

    fn line_blocks(&self, pane: Pane) -> Vec<Range<usize>> {
        let mut blocks: Vec<Range<usize>> = Vec::new();
        for selection in self.selections(pane).iter() {
            let span = self.line_span(selection);
            match blocks.last_mut() {
                Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
                _ => blocks.push(span),
            }
        }
        blocks
    }

    pub fn has_multiline_selection(&self, pane: Pane) -> bool {
        self.selections(pane).iter().any(|s| {
            let rope = self.rope();
            rope.char_to_line(s.start()) != rope.char_to_line(s.end())
        })
    }

    pub fn indent(&mut self, pane: Pane, indent: Indent) -> bool {
        if self.has_multiline_selection(pane) {
            return self.shift_lines(pane, indent, true);
        }
        self.replace_each(pane, EditKind::Other, |rope, _, s| {
            let new = if indent.use_spaces {
                let column = text::visual_column(rope, s.start(), indent.width);
                " ".repeat(indent.width - column % indent.width.max(1))
            } else {
                "\t".into()
            };
            let len = new.len();
            (s.range(), new, len)
        })
    }

    pub fn shift_lines(&mut self, pane: Pane, indent: Indent, deeper: bool) -> bool {
        let rope = self.rope();
        let unit = indent.unit();
        let mut edits = Vec::new();
        for line in self.line_blocks(pane).into_iter().flatten() {
            let start = rope.line_to_char(line);
            let content = text::line_text(rope, line);
            if deeper {
                if !content.is_empty() {
                    edits.push((start, start, unit.as_str()));
                }
                continue;
            }
            let mut column = 0;
            let mut remove = 0;
            for c in text::indentation(&content).chars() {
                if column >= indent.width {
                    break;
                }
                column = text::advance_column(column, c, indent.width);
                remove += 1;
            }
            edits.push((start, start + remove, ""));
        }
        let tx = Transaction::replace_all(rope, edits);
        let after = self.selections(pane).transform(|s| {
            let edge = |at: usize| {
                let keep = !s.is_empty() && rope.line_to_char(rope.char_to_line(at)) == at;
                tx.map(at, if keep { Bias::Before } else { Bias::After })
            };
            Selection::new(edge(s.anchor), edge(s.head))
        });
        self.apply(pane, tx, Some(after), EditKind::Other)
    }

    pub fn transform_lines(&mut self, pane: Pane, op: LineOp, tab_width: usize) -> bool {
        let selected = self.selections(pane).iter().any(|s| !s.is_empty());
        let lines = if selected {
            self.selected_line_range(pane)
        } else {
            0..self.rope().len_lines()
        };
        self.rewrite_lines(pane, lines, selected, |lines| op.apply(lines, tab_width))
    }

    fn rewrite_lines(
        &mut self,
        pane: Pane,
        lines: Range<usize>,
        reselect: bool,
        f: impl FnOnce(Vec<&str>) -> Vec<String>,
    ) -> bool {
        let rope = self.rope();
        let mut lines = lines;
        let whole = lines.end == rope.len_lines();
        let trailing = whole && lines.len() > 1 && text::line_text(rope, lines.end - 1).is_empty();
        if trailing {
            lines.end -= 1;
        }
        let start = text::line_start(rope, lines.start);
        let end = text::line_end(rope, lines.end - 1);
        let content: Vec<String> = lines.map(|l| text::line_text(rope, l)).collect();
        let result = f(content.iter().map(String::as_str).collect());
        let new = result.join(self.eol.as_str());
        let end = if result.is_empty() && end < rope.len_chars() {
            text::next_grapheme(rope, end)
        } else {
            end
        };
        let len = new.chars().count();
        let tx = Transaction::replace_minimal(rope, start, end, &new);
        let after = reselect.then(|| Selections::single(Selection::new(start, start + len)));
        self.apply(pane, tx, after, EditKind::Other)
    }

    pub fn change_case(&mut self, pane: Pane, op: CaseOp, word_chars: &str) -> bool {
        let rope = self.rope();
        let selections = self.selections(pane).transform(|s| {
            if s.is_empty() {
                let word = text::word_at(rope, s.head, word_chars);
                Selection::new(word.start, word.end)
            } else {
                *s
            }
        });
        let edits: Vec<_> = selections
            .iter()
            .map(|s| {
                (
                    s.start(),
                    s.end(),
                    op.apply(&rope.slice(s.range()).to_string()),
                )
            })
            .collect();
        let tx = Transaction::replace_all(rope, edits);
        let after = selections.transform(|s| {
            Selection::new(
                tx.map(s.start(), Bias::Before),
                tx.map(s.end(), Bias::After),
            )
        });
        self.apply(pane, tx, Some(after), EditKind::Other)
    }

    pub fn duplicate(&mut self, pane: Pane) -> bool {
        let rope = self.rope();
        let selections = self.selections(pane).clone();
        if selections.is_empty() {
            return self.duplicate_lines(pane);
        }
        let edits: Vec<_> = selections
            .iter()
            .map(|s| (s.end(), s.end(), rope.slice(s.range()).to_string()))
            .collect();
        let tx = Transaction::replace_all(rope, edits);
        let after = selections.transform(|s| {
            let start = tx.map(s.end(), Bias::Before);
            Selection::new(start, start + s.len())
        });
        self.apply(pane, tx, Some(after), EditKind::Other)
    }

    fn duplicate_lines(&mut self, pane: Pane) -> bool {
        let rope = self.rope();
        let eol = self.eol.as_str();
        let edits: Vec<_> = self
            .line_blocks(pane)
            .into_iter()
            .flatten()
            .map(|line| {
                let end = text::line_end(rope, line);
                (end, end, format!("{eol}{}", text::line_text(rope, line)))
            })
            .collect();
        let tx = Transaction::replace_all(rope, edits);
        let after = self.selections(pane).mapped(&tx, Bias::Before);
        self.apply(pane, tx, Some(after), EditKind::Other)
    }

    pub fn move_lines(&mut self, pane: Pane, down: bool) -> bool {
        let rope = self.rope();
        let lines = self.selected_line_range(pane);
        let block = if down {
            if lines.end >= rope.len_lines() {
                return false;
            }
            lines.start..lines.end + 1
        } else {
            if lines.start == 0 {
                return false;
            }
            lines.start - 1..lines.end
        };
        let neighbour = if down { block.end - 1 } else { block.start };
        let shift = text::line_text(rope, neighbour).chars().count() + self.eol.as_str().len();
        let after = self.selections(pane).transform(|s| {
            let shifted = |at: usize| {
                if down {
                    at + shift
                } else {
                    at.saturating_sub(shift)
                }
            };
            Selection::new(shifted(s.anchor), shifted(s.head))
        });
        let start = text::line_start(rope, block.start);
        let end = text::line_end(rope, block.end - 1);
        let mut content: Vec<String> = block.map(|l| text::line_text(rope, l)).collect();
        if down {
            content.rotate_right(1);
        } else {
            content.rotate_left(1);
        }
        let new = content.join(self.eol.as_str());
        let tx = Transaction::replace(rope, start, end, &new);
        self.apply(pane, tx, Some(after), EditKind::Other)
    }

    pub fn join_lines(&mut self, pane: Pane) -> bool {
        let mut lines = self.selected_line_range(pane);
        if lines.len() < 2 {
            lines.end = (lines.end + 1).min(self.rope().len_lines());
        }
        self.rewrite_lines(pane, lines, false, |lines| {
            let mut out = String::new();
            for (index, line) in lines.into_iter().enumerate() {
                let line = if index == 0 { line } else { line.trim_start() };
                if index > 0 && !out.is_empty() && !out.ends_with([' ', '\t']) && !line.is_empty() {
                    out.push(' ');
                }
                out.push_str(line);
            }
            vec![out]
        })
    }

    pub fn split_lines(&mut self, pane: Pane, columns: usize) -> bool {
        let lines = self.selected_line_range(pane);
        self.rewrite_lines(pane, lines, true, |lines| {
            lines
                .into_iter()
                .flat_map(|l| wrap_words(l, columns.max(1)))
                .collect()
        })
    }

    pub fn delete_lines(&mut self, pane: Pane) -> bool {
        let lines: Vec<usize> = self.line_blocks(pane).into_iter().flatten().collect();
        self.remove_lines(pane, lines)
    }

    pub fn remove_lines(&mut self, pane: Pane, lines: impl IntoIterator<Item = usize>) -> bool {
        let rope = self.rope();
        let mut ranges: Vec<Range<usize>> = Vec::new();
        for line in lines {
            let start = text::line_start(rope, line);
            let end = text::line_start(rope, line + 1);
            match ranges.last_mut() {
                Some(last) if last.end == start => last.end = end,
                _ => ranges.push(start..end),
            }
        }
        if let Some(last) = ranges.last_mut()
            && last.end == rope.len_chars()
            && last.start > 0
            && text::line_end(rope, rope.len_lines() - 1) == last.end
        {
            last.start = text::prev_grapheme(rope, last.start);
        }
        let tx = Transaction::replace_all(rope, ranges.into_iter().map(|r| (r.start, r.end, "")));
        self.apply(pane, tx, None, EditKind::Other)
    }

    pub fn lines_text(&self, lines: impl IntoIterator<Item = usize>) -> String {
        let eol = self.eol.as_str();
        lines
            .into_iter()
            .map(|line| text::line_text(self.rope(), line) + eol)
            .collect()
    }

    pub fn replace_lines(&mut self, pane: Pane, lines: &[usize], new: &str) -> bool {
        let rope = self.rope();
        let edits = lines
            .iter()
            .map(|l| (text::line_start(rope, *l), text::line_end(rope, *l), new));
        let tx = Transaction::replace_all(rope, edits);
        self.apply(pane, tx, None, EditKind::Other)
    }

    pub fn insert_blank_line(&mut self, pane: Pane, below: bool) -> bool {
        let rope = self.rope();
        let line = self.caret_line(pane);
        let at = if below {
            text::line_end(rope, line)
        } else {
            text::line_start(rope, line)
        };
        let tx = Transaction::replace(rope, at, at, self.eol.as_str());
        let caret = if below {
            at + self.eol.as_str().len()
        } else {
            at
        };
        self.apply(pane, tx, Some(Selections::caret(caret)), EditKind::Other)
    }

    pub fn comment_lines(&mut self, pane: Pane, marker: &str, action: CommentAction) -> bool {
        let rope = self.rope();
        let lines: Vec<(usize, String)> = self
            .line_blocks(pane)
            .into_iter()
            .flatten()
            .map(|l| (l, text::line_text(rope, l)))
            .collect();
        let relevant = || {
            let single = lines.len() == 1;
            lines
                .iter()
                .filter(move |(_, t)| single || !t.trim().is_empty())
        };
        let commented = relevant().all(|(_, t)| t.trim_start().starts_with(marker));
        let remove =
            action == CommentAction::Remove || (action == CommentAction::Toggle && commented);
        let column = relevant()
            .map(|(_, t)| text::indentation(t).chars().count())
            .min()
            .unwrap_or(0);
        let edits: Vec<_> = relevant()
            .filter_map(|(line, content)| {
                let start = rope.line_to_char(*line);
                if !remove {
                    let at = start + column;
                    return Some((at, at, format!("{marker} ")));
                }
                let indent = text::indentation(content);
                let rest = content[indent.len()..].strip_prefix(marker)?;
                let at = start + indent.chars().count();
                let len = marker.chars().count() + usize::from(rest.starts_with(' '));
                Some((at, at + len, String::new()))
            })
            .collect();
        let tx = Transaction::replace_all(rope, edits);
        self.apply(pane, tx, None, EditKind::Other)
    }

    pub fn comment_block(&mut self, pane: Pane, open: &str, close: &str, add: bool) -> bool {
        let rope = self.rope();
        let mut edits = Vec::new();
        for selection in self.selections(pane).iter() {
            let range = if selection.is_empty() {
                let line = rope.char_to_line(selection.head);
                text::line_start(rope, line)..text::line_end(rope, line)
            } else {
                selection.range()
            };
            if add {
                edits.push((range.start, range.start, open));
                edits.push((range.end, range.end, close));
                continue;
            }
            let content = rope.slice(range.clone()).to_string();
            let trimmed = content.trim();
            if trimmed.len() < open.len() + close.len()
                || !trimmed.starts_with(open)
                || !trimmed.ends_with(close)
            {
                continue;
            }
            let lead = content[..content.len() - content.trim_start().len()]
                .chars()
                .count();
            let start = range.start + lead;
            let end = start + trimmed.chars().count();
            edits.push((start, start + open.chars().count(), ""));
            edits.push((end - close.chars().count(), end, ""));
        }
        let tx = Transaction::replace_all(rope, edits);
        let after = self.selections(pane).transform(|s| {
            if s.is_empty() {
                return Selection::caret(tx.map(s.head, Bias::After));
            }
            Selection::new(
                tx.map(s.start(), Bias::Before),
                tx.map(s.end(), Bias::After),
            )
        });
        self.apply(pane, tx, Some(after), EditKind::Other)
    }

    pub fn select_columns(
        &mut self,
        pane: Pane,
        from: (usize, usize),
        to: (usize, usize),
        tab_width: usize,
    ) {
        let rope = self.rope();
        let last = rope.len_lines() - 1;
        let (first, end) = (from.0.min(to.0), from.0.max(to.0).min(last));
        let ranges: Vec<_> = (first..=end)
            .map(|line| {
                Selection::new(
                    text::position_at_column(rope, line, from.1, tab_width),
                    text::position_at_column(rope, line, to.1, tab_width),
                )
            })
            .collect();
        let primary = if to.0 >= from.0 { ranges.len() - 1 } else { 0 };
        self.set_selections(pane, Selections::from_ranges(ranges, primary));
    }

    pub fn column_insert(
        &mut self,
        pane: Pane,
        tab_width: usize,
        mut value: impl FnMut(usize) -> String,
    ) -> bool {
        let rope = self.rope();
        let selections = self.selections(pane);
        let targets: Vec<(usize, usize, usize)> = if selections.is_multiple() {
            selections
                .iter()
                .map(|s| (rope.char_to_line(s.start()), s.start(), s.end()))
                .collect()
        } else {
            let head = selections.primary().start();
            let column = text::visual_column(rope, head, tab_width);
            let last = if selections.is_empty() {
                rope.len_lines()
            } else {
                self.line_span(&selections.primary()).end
            };
            (rope.char_to_line(head)..last)
                .map(|line| {
                    let at = text::position_at_column(rope, line, column, tab_width);
                    (line, at, at)
                })
                .collect()
        };
        let wanted = targets
            .iter()
            .map(|(_, start, _)| text::visual_column(rope, *start, tab_width))
            .max()
            .unwrap_or(0);
        let edits: Vec<_> = targets
            .into_iter()
            .enumerate()
            .map(|(index, (line, start, end))| {
                let short = start == text::line_end(rope, line);
                let padding = if short {
                    wanted - text::visual_column(rope, start, tab_width)
                } else {
                    0
                };
                (start, end, " ".repeat(padding) + &value(index))
            })
            .collect();
        let tx = Transaction::replace_all(rope, edits);
        self.apply(pane, tx, None, EditKind::Other)
    }

    pub fn select_word(&mut self, pane: Pane, position: usize, word_chars: &str) {
        let word = text::word_at(self.rope(), position, word_chars);
        self.select(pane, word.start, word.end);
    }

    pub fn word_under_caret(&self, pane: Pane, word_chars: &str) -> Option<Range<usize>> {
        let selection = self.selections(pane).primary();
        if !selection.is_empty() {
            return Some(selection.range());
        }
        let word = text::word_at(self.rope(), selection.head, word_chars);
        let first = self.rope().get_char(word.start)?;
        (!word.is_empty() && text::classify(first, word_chars) == CharClass::Word).then_some(word)
    }
}

fn wrap_words(line: &str, columns: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut width = 0;
    for word in line.split_inclusive(' ') {
        let len = word.trim_end().chars().count();
        if width > 0 && width + len > columns {
            if let Some(last) = out.last_mut() {
                last.truncate(last.trim_end().len());
            }
            out.push(String::new());
            width = 0;
        }
        if let Some(last) = out.last_mut() {
            last.push_str(word);
        }
        width += word.chars().count();
    }
    out
}
