use bytepad_core::{
    Rope,
    document::{DirtyLines, Document},
    text,
};
use bytepad_syntax::{Language, LanguageRegistry, Lexer, Span, StateId};
use std::{sync::Arc, time::Instant};

pub const GIANT_LINE: usize = 10_000;

#[derive(Clone, Copy, Default)]
struct LineFold {
    delta: i16,
    min: i16,
}

struct Tail {
    start: usize,
    valid: usize,
}

pub struct Highlighter {
    lexer: Option<Lexer>,
    states: Vec<StateId>,
    folds: Vec<LineFold>,
    valid: usize,
    tail: Option<Tail>,
    scratch: Vec<Span>,
}

impl Highlighter {
    pub fn new(language: Option<Arc<Language>>, registry: &LanguageRegistry) -> Self {
        Self {
            lexer: language.map(|l| Lexer::new(l, registry)),
            states: vec![StateId::default()],
            folds: vec![LineFold::default()],
            valid: 0,
            tail: None,
            scratch: Vec::new(),
        }
    }

    pub fn language(&self) -> Option<&Arc<Language>> {
        self.lexer.as_ref().map(Lexer::language)
    }

    pub fn sync(&mut self, document: &mut Document) -> Option<DirtyLines> {
        let lines = document.rope().len_lines();
        let Some(dirty) = document.take_dirty_lines() else {
            self.resize(lines);
            return None;
        };
        let old = self.states.len();
        let keep = dirty.first + 1;
        let tail = dirty.untouched_tail;
        if keep + tail > old || keep + tail > lines {
            self.states.truncate(keep);
            self.folds.truncate(keep);
            self.resize(lines);
            self.valid = self.valid.min(dirty.first);
            self.tail = None;
            return Some(dirty);
        }
        let shift = |at: usize| (at + lines).saturating_sub(old);
        let previous = match self.tail.take() {
            Some(previous) if previous.valid + tail > old => Some(Tail {
                start: shift(previous.start).max(lines - tail),
                valid: shift(previous.valid),
            }),
            None if self.valid + tail > old => Some(Tail {
                start: lines - tail,
                valid: shift(self.valid),
            }),
            _ => None,
        };
        let gap = lines - tail - keep;
        self.states.splice(
            keep..old - tail,
            std::iter::repeat_n(StateId::default(), gap),
        );
        self.folds.splice(
            keep..old - tail,
            std::iter::repeat_n(LineFold::default(), gap),
        );
        self.valid = self.valid.min(dirty.first);
        self.tail = previous;
        Some(dirty)
    }

    fn resize(&mut self, lines: usize) {
        self.states.resize(lines, StateId::default());
        self.folds.resize(lines, LineFold::default());
        self.valid = self.valid.min(lines.saturating_sub(1));
    }

    pub fn advance(&mut self, rope: &Rope, until: usize, deadline: Option<Instant>) -> bool {
        let Some(lexer) = &mut self.lexer else {
            return true;
        };
        let until = until.min(self.states.len().saturating_sub(1));
        let mut counter = 0u32;
        let mut buffer = String::new();
        while self.valid < until {
            counter += 1;
            if counter.is_multiple_of(64) && deadline.is_some_and(|d| Instant::now() > d) {
                return false;
            }
            let line = self.valid;
            let entry = self.states[line];
            let slice = rope.line(line);
            let length = text::content_len(slice);
            let (exit, fold) = if length > GIANT_LINE {
                (entry, LineFold::default())
            } else {
                buffer.clear();
                buffer.extend(slice.slice(..length).chunks());
                let result = lexer.line(&buffer, entry, &mut self.scratch);
                let fold = LineFold {
                    delta: result.fold_delta.clamp(-9999, 9999) as i16,
                    min: result.fold_min.clamp(-9999, 0) as i16,
                };
                (result.state, fold)
            };
            self.folds[line] = fold;
            let next = line + 1;
            if let Some(tail) = &self.tail
                && next >= tail.start
            {
                if next < tail.valid && self.states[next] == exit {
                    self.valid = tail.valid;
                    self.tail = None;
                    continue;
                }
                if next >= tail.valid {
                    self.tail = None;
                }
            }
            self.states[next] = exit;
            self.valid = next;
        }
        true
    }

    pub fn is_complete(&self) -> bool {
        self.lexer.is_none() || self.valid + 1 >= self.states.len()
    }

    pub fn spans(&mut self, line: usize, content: &str, spans: &mut Vec<Span>) {
        spans.clear();
        if line > self.valid {
            return;
        }
        if let Some(lexer) = &mut self.lexer {
            let result = lexer.line(content, self.states[line], spans);
            self.folds[line] = LineFold {
                delta: result.fold_delta.clamp(-9999, 9999) as i16,
                min: result.fold_min.clamp(-9999, 0) as i16,
            };
        }
    }

    fn by_indentation(&self) -> bool {
        self.lexer
            .as_ref()
            .is_none_or(|l| l.language().folds_by_indentation())
    }

    pub fn is_fold_header(&self, rope: &Rope, line: usize) -> bool {
        if self.by_indentation() {
            let Some(own) = indent_of(rope, line) else {
                return false;
            };
            return (line + 1..rope.len_lines().min(line + 50))
                .find_map(|next| indent_of(rope, next))
                .is_some_and(|next| next > own);
        }
        self.folds.get(line).is_some_and(|f| f.delta > f.min)
    }

    pub fn fold_range(&mut self, rope: &Rope, line: usize) -> Option<(usize, usize)> {
        if !self.is_fold_header(rope, line) {
            return None;
        }
        let lines = rope.len_lines();
        if self.by_indentation() {
            let own = indent_of(rope, line)?;
            let mut last = line;
            for next in line + 1..lines {
                match indent_of(rope, next) {
                    Some(indent) if indent <= own => break,
                    Some(_) => last = next,
                    None => {}
                }
            }
            return (last > line).then_some((line + 1, last + 1));
        }
        let mut level = i32::from(self.folds[line].delta - self.folds[line].min);
        for next in line + 1..lines {
            self.advance(rope, next + 1, None);
            let fold = self.folds[next];
            if level + i32::from(fold.min) <= 0 {
                return (next > line + 1).then_some((line + 1, next));
            }
            level += i32::from(fold.delta);
        }
        (lines > line + 1).then_some((line + 1, lines))
    }

    pub fn fold_headers(&mut self, rope: &Rope) -> Vec<(usize, usize)> {
        self.advance(rope, usize::MAX, None);
        if self.by_indentation() {
            return self.indentation_levels(rope);
        }
        let mut level = 0i32;
        let mut headers = Vec::new();
        for (line, fold) in self.folds.iter().enumerate() {
            if fold.delta > fold.min {
                headers.push((line, (level + i32::from(fold.min)).max(0) as usize + 1));
            }
            level += i32::from(fold.delta);
        }
        headers
    }

    fn indentation_levels(&self, rope: &Rope) -> Vec<(usize, usize)> {
        let mut stack: Vec<usize> = Vec::new();
        let mut headers = Vec::new();
        for line in 0..rope.len_lines() {
            let Some(indent) = indent_of(rope, line) else {
                continue;
            };
            while stack.last().is_some_and(|top| *top >= indent) {
                stack.pop();
            }
            stack.push(indent);
            if self.is_fold_header(rope, line) {
                headers.push((line, stack.len()));
            }
        }
        headers
    }

    pub fn enclosing_header(&mut self, rope: &Rope, line: usize) -> Option<usize> {
        self.advance(rope, line + 1, None);
        (line.saturating_sub(20_000)..=line).rev().find(|header| {
            self.is_fold_header(rope, *header)
                && (*header == line
                    || self
                        .fold_range(rope, *header)
                        .is_some_and(|(_, end)| end >= line))
        })
    }
}

fn indent_of(rope: &Rope, line: usize) -> Option<usize> {
    let mut width = 0;
    for c in rope.line(line).chars() {
        match c {
            ' ' => width += 1,
            '\t' => width = text::advance_column(width, c, 4),
            '\n' | '\r' => return None,
            _ => return Some(width),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytepad_core::document::{DocumentId, Pane};

    fn open(source: &str, id: &str) -> (Document, Highlighter, LanguageRegistry) {
        let registry = LanguageRegistry::new();
        let document = Document::from_bytes(DocumentId(1), "t", source.as_bytes(), None);
        let highlighter = Highlighter::new(registry.get(id), &registry);
        (document, highlighter, registry)
    }

    #[test]
    fn incremental_states_match_a_fresh_pass() {
        let mut seed = 7u64;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let source = "int main() {\n  /* a\n b */\n  if (x) {\n    y();\n  }\n}\n".repeat(20);
        let (mut document, mut highlighter, registry) = open(&source, "c");
        highlighter.sync(&mut document);
        highlighter.advance(document.rope(), usize::MAX, None);
        for round in 0..300 {
            for _ in 0..=next(2) {
                let len = document.len() + 1;
                document.select(Pane::Main, next(len), next(len).min(len - 1));
                let start = document.selections(Pane::Main).primary().start();
                document.select(Pane::Main, start, (start + next(12)).min(len - 1));
                document.paste(Pane::Main, ["/*", "*/", "{", "}\n", "\n\n", "x"][next(6)]);
                if next(3) == 0 {
                    highlighter.sync(&mut document);
                    highlighter.advance(document.rope(), next(60), None);
                }
            }
            highlighter.sync(&mut document);
            highlighter.advance(document.rope(), usize::MAX, None);
            let mut fresh = Highlighter::new(registry.get("c"), &registry);
            fresh.resize(document.rope().len_lines());
            fresh.advance(document.rope(), usize::MAX, None);
            let mut a = Vec::new();
            let mut b = Vec::new();
            for line in 0..document.rope().len_lines() {
                let content = text::line_text(document.rope(), line);
                highlighter.spans(line, &content, &mut a);
                fresh.spans(line, &content, &mut b);
                let flat = |s: &[Span]| {
                    s.iter()
                        .map(|s| (s.start, s.end, s.style))
                        .collect::<Vec<_>>()
                };
                assert_eq!(flat(&a), flat(&b), "round {round} line {line}");
            }
        }
    }

    #[test]
    fn folds_keep_the_closing_line() {
        let (mut document, mut highlighter, _) = open(
            "f() {\n  if (a) {\n    b;\n  } else {\n    c;\n  }\n}\nz",
            "c",
        );
        highlighter.sync(&mut document);
        highlighter.advance(document.rope(), usize::MAX, None);
        assert_eq!(highlighter.fold_range(document.rope(), 0), Some((1, 6)));
        assert_eq!(highlighter.fold_range(document.rope(), 1), Some((2, 3)));
        assert_eq!(highlighter.fold_range(document.rope(), 3), Some((4, 5)));
        assert_eq!(
            highlighter.fold_headers(document.rope()),
            [(0, 1), (1, 2), (3, 2)]
        );
    }
}
