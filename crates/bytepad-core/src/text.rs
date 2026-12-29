use ropey::{Rope, RopeSlice};
use serde::{Deserialize, Serialize};
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Eol {
    Crlf,
    #[default]
    Lf,
    Cr,
}

impl Eol {
    pub const ALL: [Self; 3] = [Self::Crlf, Self::Lf, Self::Cr];

    pub fn native() -> Self {
        if cfg!(windows) { Self::Crlf } else { Self::Lf }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Crlf => "\r\n",
            Self::Lf => "\n",
            Self::Cr => "\r",
        }
    }

    pub fn detect(text: &str) -> Option<Self> {
        let at = text.find(['\r', '\n'])?;
        Some(match &text.as_bytes()[at..] {
            [b'\r', b'\n', ..] => Self::Crlf,
            [b'\r', ..] => Self::Cr,
            _ => Self::Lf,
        })
    }

    pub fn convert(self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\r' => {
                    chars.next_if_eq(&'\n');
                    out.push_str(self.as_str());
                }
                '\n' => out.push_str(self.as_str()),
                _ => out.push(c),
            }
        }
        out
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CharClass {
    Space,
    Newline,
    Word,
    Punctuation,
}

pub fn classify(c: char, extra_word_chars: &str) -> CharClass {
    match c {
        '\n' | '\r' => CharClass::Newline,
        c if c.is_whitespace() => CharClass::Space,
        c if c == '_' || c.is_alphanumeric() || extra_word_chars.contains(c) => CharClass::Word,
        _ => CharClass::Punctuation,
    }
}

pub fn line_count(rope: &Rope) -> usize {
    rope.len_lines()
}

pub fn line_start(rope: &Rope, line: usize) -> usize {
    rope.line_to_char(line.min(rope.len_lines()))
}

pub fn line_end(rope: &Rope, line: usize) -> usize {
    if line >= rope.len_lines() {
        return rope.len_chars();
    }
    let start = rope.line_to_char(line);
    start + content_len(rope.line(line))
}

pub fn content_len(line: RopeSlice<'_>) -> usize {
    let mut len = line.len_chars();
    let mut chars = line.chars_at(len);
    match chars.prev() {
        Some('\n') => {
            len -= 1;
            if chars.prev() == Some('\r') {
                len -= 1;
            }
        }
        Some('\r') => len -= 1,
        _ => {}
    }
    len
}

pub fn line_text(rope: &Rope, line: usize) -> String {
    if line >= rope.len_lines() {
        return String::new();
    }
    let slice = rope.line(line);
    slice.slice(..content_len(slice)).to_string()
}

const GRAPHEME_WINDOW: usize = 64;

pub fn next_grapheme(rope: &Rope, position: usize) -> usize {
    let len = rope.len_chars();
    if position >= len {
        return len;
    }
    let end = (position + GRAPHEME_WINDOW).min(len);
    let window = rope.slice(position..end).to_string();
    let first = window
        .graphemes(true)
        .next()
        .map_or(1, |g| g.chars().count());
    position + first
}

pub fn prev_grapheme(rope: &Rope, position: usize) -> usize {
    let position = position.min(rope.len_chars());
    if position == 0 {
        return 0;
    }
    let start = position.saturating_sub(GRAPHEME_WINDOW);
    let window = rope.slice(start..position).to_string();
    let mut cursor = GraphemeCursor::new(window.len(), window.len(), true);
    match cursor.prev_boundary(&window, 0) {
        Ok(Some(at)) => start + window[..at].chars().count(),
        _ => position - 1,
    }
}

pub fn next_word(rope: &Rope, position: usize, extra: &str) -> usize {
    let mut chars = rope.chars_at(position.min(rope.len_chars())).peekable();
    let Some(&first) = chars.peek() else {
        return rope.len_chars();
    };
    let class = classify(first, extra);
    if class == CharClass::Newline {
        return next_grapheme(rope, position);
    }
    let mut at = position;
    while chars.next_if(|c| classify(*c, extra) == class).is_some() {
        at += 1;
    }
    if class != CharClass::Space {
        while chars
            .next_if(|c| classify(*c, extra) == CharClass::Space)
            .is_some()
        {
            at += 1;
        }
    }
    at
}

pub fn prev_word(rope: &Rope, position: usize, extra: &str) -> usize {
    let mut at = position.min(rope.len_chars());
    let mut chars = rope.chars_at(at);
    let mut current = chars.prev();
    while current.is_some_and(|c| classify(c, extra) == CharClass::Space) {
        at -= 1;
        current = chars.prev();
    }
    let Some(first) = current else { return at };
    let class = classify(first, extra);
    if class == CharClass::Newline {
        return if at == position {
            prev_grapheme(rope, at)
        } else {
            at
        };
    }
    while current.is_some_and(|c| classify(c, extra) == class) {
        at -= 1;
        current = chars.prev();
    }
    at
}

pub fn word_at(rope: &Rope, position: usize, extra: &str) -> std::ops::Range<usize> {
    let len = rope.len_chars();
    let position = position.min(len);
    let is_word = |c: char| classify(c, extra) == CharClass::Word;
    let after = rope.get_char(position).filter(|_| position < len);
    let before = position.checked_sub(1).and_then(|p| rope.get_char(p));
    let class = match (after, before) {
        (Some(c), _) if is_word(c) => CharClass::Word,
        (_, Some(c)) if is_word(c) => CharClass::Word,
        (Some(c), _) if classify(c, extra) != CharClass::Newline => classify(c, extra),
        (_, Some(c)) => classify(c, extra),
        _ => return position..position,
    };
    if class == CharClass::Newline {
        return position..position;
    }
    let mut start = position;
    let mut back = rope.chars_at(position);
    while back.prev().is_some_and(|c| classify(c, extra) == class) {
        start -= 1;
    }
    let forward = rope
        .chars_at(position)
        .take_while(|c| classify(*c, extra) == class)
        .count();
    start..position + forward
}

const COLUMN_SCAN: usize = 100_000;

pub fn visual_column(rope: &Rope, position: usize, tab_width: usize) -> usize {
    let line = rope.char_to_line(position.min(rope.len_chars()));
    let start = rope.line_to_char(line);
    if position - start > COLUMN_SCAN {
        return position - start;
    }
    rope.slice(start..position)
        .chars()
        .fold(0, |column, c| advance_column(column, c, tab_width))
}

pub fn advance_column(column: usize, c: char, tab_width: usize) -> usize {
    if c == '\t' {
        let width = tab_width.max(1);
        (column / width + 1) * width
    } else {
        column + 1
    }
}

pub fn position_at_column(rope: &Rope, line: usize, target: usize, tab_width: usize) -> usize {
    let start = line_start(rope, line);
    let end = line_end(rope, line);
    if end - start > COLUMN_SCAN {
        return (start + target).min(end);
    }
    let mut column = 0;
    for (offset, c) in rope.slice(start..end).chars().enumerate() {
        let next = advance_column(column, c, tab_width);
        if next > target {
            return start + offset + usize::from(next - target < target - column);
        }
        column = next;
    }
    end
}

pub fn matching_bracket(rope: &Rope, position: usize) -> Option<(usize, usize)> {
    const SCAN_LIMIT: usize = 2_000_000;
    let pair = |c: char| match c {
        '(' => Some((')', true)),
        '[' => Some((']', true)),
        '{' => Some(('}', true)),
        ')' => Some(('(', false)),
        ']' => Some(('[', false)),
        '}' => Some(('{', false)),
        _ => None,
    };
    let candidate = |at: usize| rope.get_char(at).and_then(|c| pair(c).map(|p| (at, c, p)));
    let (at, open, (close, forward)) = position
        .checked_sub(1)
        .and_then(candidate)
        .or_else(|| candidate(position))?;
    let mut depth = 0usize;
    let mut scan = |c: char| {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
        }
        depth == 0
    };
    if forward {
        let offset = rope.chars_at(at).take(SCAN_LIMIT).position(scan)?;
        Some((at, at + offset))
    } else {
        let mut chars = rope.chars_at(at + 1);
        for offset in 0..SCAN_LIMIT {
            if scan(chars.prev()?) {
                return Some((at, at - offset));
            }
        }
        None
    }
}

pub fn indentation(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eol_detection_and_conversion() {
        assert_eq!(Eol::detect("a\r\nb"), Some(Eol::Crlf));
        assert_eq!(Eol::detect("a\rb"), Some(Eol::Cr));
        assert_eq!(Eol::detect("ab"), None);
        assert_eq!(Eol::Crlf.convert("a\nb\r\nc\rd"), "a\r\nb\r\nc\r\nd");
    }

    #[test]
    fn graphemes_are_units() {
        let rope = Rope::from_str("a\r\ne\u{301}👨‍👩‍👧z");
        assert_eq!(next_grapheme(&rope, 1), 3);
        assert_eq!(prev_grapheme(&rope, 3), 1);
        assert_eq!(next_grapheme(&rope, 3), 5);
        assert_eq!(next_grapheme(&rope, 5), 10);
        assert_eq!(prev_grapheme(&rope, 10), 5);
    }

    #[test]
    fn words() {
        let rope = Rope::from_str("foo_bar  += baz\nqux");
        assert_eq!(next_word(&rope, 0, ""), 9);
        assert_eq!(prev_word(&rope, 12, ""), 9);
        assert_eq!(word_at(&rope, 3, ""), 0..7);
        assert_eq!(word_at(&rope, 7, ""), 0..7);
    }

    #[test]
    fn columns_expand_tabs() {
        let rope = Rope::from_str("\tab\nxyz");
        assert_eq!(visual_column(&rope, 2, 4), 5);
        assert_eq!(position_at_column(&rope, 0, 4, 4), 1);
        assert_eq!(position_at_column(&rope, 1, 9, 4), 7);
    }

    #[test]
    fn brackets() {
        let rope = Rope::from_str("f(a[1], (b))");
        assert_eq!(matching_bracket(&rope, 1), Some((1, 11)));
        assert_eq!(matching_bracket(&rope, 12), Some((11, 1)));
        assert_eq!(matching_bracket(&rope, 0), None);
    }
}
