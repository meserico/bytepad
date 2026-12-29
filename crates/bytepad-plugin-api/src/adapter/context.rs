use std::borrow::Cow;
use std::ops::Range;

use super::ViewState;
use crate::port::EditorPort;
use crate::sci;
use crate::types::ViewId;

const SCAN_CHUNK: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharClass {
    Space,
    NewLine,
    Word,
    Punctuation,
}

pub struct Context<'a> {
    pub port: &'a mut dyn EditorPort,
    pub view: ViewId,
    pub state: &'a mut ViewState,
}

pub fn lossy(bytes: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(bytes)
}

pub fn ordered(a: usize, b: usize) -> Range<usize> {
    a.min(b)..a.max(b)
}

impl Context<'_> {
    pub fn length(&self) -> usize {
        self.port.length(self.view)
    }

    pub fn position(&self, raw: i64) -> usize {
        let position = usize::try_from(raw).unwrap_or(0).min(self.length());
        self.port.floor_boundary(self.view, position)
    }

    pub fn position_or_end(&self, raw: i64) -> usize {
        if raw < 0 {
            self.length()
        } else {
            self.position(raw)
        }
    }

    pub fn line(&self, raw: i64) -> usize {
        usize::try_from(raw)
            .unwrap_or(0)
            .min(self.line_count().saturating_sub(1))
    }

    pub fn valid_line(&self, raw: i64) -> Option<usize> {
        usize::try_from(raw)
            .ok()
            .filter(|&line| line < self.line_count())
    }

    pub fn line_count(&self) -> usize {
        self.port.line_count(self.view).max(1)
    }

    pub fn line_of(&self, position: usize) -> usize {
        self.port.line_from_position(self.view, position)
    }

    pub fn line_start(&self, line: usize) -> usize {
        if line >= self.line_count() {
            self.length()
        } else {
            self.port.position_from_line(self.view, line)
        }
    }

    pub fn line_end(&self, line: usize) -> usize {
        self.port.line_end_position(self.view, line)
    }

    pub fn text(&self, range: Range<usize>) -> String {
        if range.start >= range.end {
            return String::new();
        }
        self.port.text(self.view, range)
    }

    pub fn next(&self, position: usize) -> usize {
        let length = self.length();
        (1..=4)
            .map(|step| {
                self.port
                    .floor_boundary(self.view, (position + step).min(length))
            })
            .find(|&next| next > position)
            .unwrap_or(length)
    }

    pub fn previous(&self, position: usize) -> usize {
        match position {
            0 => 0,
            _ => self.port.floor_boundary(self.view, position - 1),
        }
    }

    pub fn step(&self, position: usize, forward: bool) -> usize {
        if forward {
            let next = self.next(position);
            let after = self.next(next);
            if self.text(position..after) == "\r\n" {
                after
            } else {
                next
            }
        } else {
            let previous = self.previous(position);
            let before = self.previous(previous);
            if self.text(before..position) == "\r\n" {
                before
            } else {
                previous
            }
        }
    }

    pub fn character(&self, position: usize) -> Option<char> {
        self.text(position..self.next(position)).chars().next()
    }

    pub fn character_before(&self, position: usize) -> Option<char> {
        self.text(self.previous(position)..position)
            .chars()
            .next_back()
    }

    pub fn byte(&self, raw: i64) -> u8 {
        match usize::try_from(raw) {
            Ok(position) if position < self.length() => {
                let start = self.position(raw);
                self.text(start..self.next(start))
                    .as_bytes()
                    .get(position - start)
                    .copied()
                    .unwrap_or(0)
            }
            _ => 0,
        }
    }

    pub fn class(&self, character: char) -> CharClass {
        if matches!(character, '\r' | '\n') {
            return CharClass::NewLine;
        }
        let is_word = match self.state.texts.get(&(sci::GET_WORD_CHARS, 0)) {
            Some(set) => !character.is_ascii() || set.contains(character),
            None => !character.is_ascii() || character.is_ascii_alphanumeric() || character == '_',
        };
        if is_word {
            CharClass::Word
        } else if character.is_whitespace() || character.is_control() {
            CharClass::Space
        } else {
            CharClass::Punctuation
        }
    }

    pub fn skip_forward(&self, mut position: usize, accept: impl Fn(char) -> bool) -> usize {
        let length = self.length();
        while position < length {
            let end = self
                .port
                .floor_boundary(self.view, (position + SCAN_CHUNK).min(length));
            for character in self.text(position..end).chars() {
                if !accept(character) {
                    return position;
                }
                position += character.len_utf8();
            }
        }
        position
    }

    pub fn skip_backward(&self, mut position: usize, accept: impl Fn(char) -> bool) -> usize {
        while position > 0 {
            let start = self
                .port
                .floor_boundary(self.view, position.saturating_sub(SCAN_CHUNK));
            for character in self.text(start..position).chars().rev() {
                if !accept(character) {
                    return position;
                }
                position -= character.len_utf8();
            }
        }
        position
    }

    pub fn word_start(&self, position: usize, only_word: bool) -> usize {
        let wanted = match self.character_before(position) {
            _ if only_word => CharClass::Word,
            Some(character) => self.class(character),
            None => return position,
        };
        self.skip_backward(position, |character| self.class(character) == wanted)
    }

    pub fn word_end(&self, position: usize, only_word: bool) -> usize {
        let wanted = match self.character(position) {
            _ if only_word => CharClass::Word,
            Some(character) => self.class(character),
            None => return position,
        };
        self.skip_forward(position, |character| self.class(character) == wanted)
    }

    pub fn column(&self, position: usize) -> usize {
        let start = self.line_start(self.line_of(position));
        let tab = self.tab_width();
        self.text(start..position)
            .chars()
            .fold(0, |column, character| advance(column, character, tab))
    }

    pub fn position_at_column(&self, line: usize, wanted: usize) -> usize {
        let start = self.line_start(line);
        let tab = self.tab_width();
        let mut column = 0;
        let mut position = start;
        for character in self.text(start..self.line_end(line)).chars() {
            let next = advance(column, character, tab);
            if next > wanted {
                break;
            }
            column = next;
            position += character.len_utf8();
        }
        position
    }

    pub fn tab_width(&self) -> usize {
        self.port.tab_width(self.view).max(1)
    }

    pub fn selections(&self) -> (Vec<(usize, usize)>, usize) {
        let mut selections = self.port.selections(self.view);
        if selections.is_empty() {
            selections.push((0, 0));
        }
        let main = self
            .port
            .main_selection(self.view)
            .min(selections.len() - 1);
        (selections, main)
    }

    pub fn main_selection(&self) -> (usize, usize) {
        let (selections, main) = self.selections();
        selections[main]
    }

    pub fn select(&mut self, anchor: usize, caret: usize) {
        self.select_all(vec![(anchor, caret)], 0);
    }

    pub fn select_all(&mut self, selections: Vec<(usize, usize)>, main: usize) {
        self.port.set_selections(self.view, selections, main);
    }

    pub fn go_to(&mut self, position: usize) {
        self.select(position, position);
        self.port.scroll_to_caret(self.view);
    }

    pub fn edit(&mut self, range: Range<usize>, text: &str) -> bool {
        if self.port.read_only(self.view) {
            return false;
        }
        if !range.is_empty() || !text.is_empty() {
            self.port.replace(self.view, range, text);
            self.state.revision += 1;
        }
        true
    }

    pub fn grouped<T>(&mut self, action: impl FnOnce(&mut Self) -> T) -> T {
        self.port.begin_undo(self.view);
        let result = action(self);
        self.port.end_undo(self.view);
        result
    }

    pub fn replace_selections(&mut self, text: impl Fn(&str) -> String) {
        if self.port.read_only(self.view) {
            return;
        }
        let (selections, main) = self.selections();
        let mut order: Vec<usize> = (0..selections.len()).collect();
        order.sort_by_key(|&index| ordered(selections[index].0, selections[index].1).start);
        let mut result = vec![(0, 0); selections.len()];
        self.grouped(|context| {
            let mut shift = 0i64;
            for index in order {
                let range = ordered(selections[index].0, selections[index].1);
                let moved = |position: usize| (position as i64 + shift).max(0) as usize;
                let range = moved(range.start)..moved(range.end);
                let replacement = text(&context.text(range.clone()));
                let caret = range.start + replacement.len();
                shift += replacement.len() as i64 - range.len() as i64;
                context.edit(range, &replacement);
                result[index] = (caret, caret);
            }
        });
        self.select_all(result, main);
    }
}

fn advance(column: usize, character: char, tab: usize) -> usize {
    match character {
        '\t' => (column / tab + 1) * tab,
        _ => column + 1,
    }
}
