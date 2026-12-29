use std::ops::Range;

pub type Change = (Range<usize>, String);

#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    pub start: usize,
    pub text: &'a str,
    pub code: bool,
}

impl Line<'_> {
    pub fn range(&self) -> Range<usize> {
        self.start..self.start + self.text.len()
    }

    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }
}

pub fn lines(text: &str) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut fence: Option<(char, usize)> = None;
    let mut front = false;
    for (index, whole) in text.split_inclusive('\n').enumerate() {
        let line = whole.trim_end_matches(['\r', '\n']);
        let body = line.trim_start_matches([' ', '\t', '>']);
        let mark = body.chars().next().filter(|c| matches!(c, '`' | '~'));
        let count = mark.map_or(0, |mark| body.chars().take_while(|c| *c == mark).count());
        let rest = &body[count..];
        let mut code = fence.is_some() || front;
        if front {
            front = !matches!(line.trim_end(), "---" | "...");
        } else if index == 0 && line.trim_end() == "---" && text[whole.len()..].lines().any(|l| l.trim_end() == "---") {
            (front, code) = (true, true);
        } else if let Some((open, length)) = fence {
            if mark == Some(open) && count >= length && rest.trim().is_empty() {
                fence = None;
            }
        } else if let Some(mark) = mark
            && count >= 3
            && !(mark == '`' && rest.contains('`'))
        {
            (fence, code) = (Some((mark, count)), true);
        }
        lines.push(Line {
            start,
            text: line,
            code,
        });
        start += whole.len();
    }
    lines
}

pub fn heading(line: &str) -> Option<(usize, &str)> {
    let body = line.trim_start_matches(' ');
    if line.len() - body.len() > 3 {
        return None;
    }
    let level = body.bytes().take_while(|b| *b == b'#').count();
    let rest = &body[level..];
    if !(1..=6).contains(&level) || !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let title = rest.trim();
    let open = title.trim_end_matches('#');
    let closed = open.is_empty() || open.ends_with([' ', '\t']);
    Some((level, if closed { open.trim_end() } else { title }))
}

pub fn underline(lines: &[Line], index: usize) -> Option<usize> {
    let (line, next) = (lines.get(index)?, lines.get(index + 1)?);
    let text = line.text.trim_start();
    let paragraph = !text.is_empty() && heading(line.text).is_none() && !text.starts_with(['>', '|', '<']);
    let mark = next.text.trim();
    let only = |c: char| !mark.is_empty() && mark.chars().all(|m| m == c);
    let level = match () {
        () if only('=') => 1,
        () if only('-') && marker(line.text).is_none() => 2,
        () => return None,
    };
    let indent = next.text.len() - next.text.trim_start().len();
    (paragraph && !line.code && !next.code && indent < 4).then_some(level)
}

pub fn marker(line: &str) -> Option<usize> {
    let lead = line.len() - line.trim_start_matches([' ', '\t']).len();
    let body = &line[lead..];
    let digits = body.bytes().take_while(u8::is_ascii_digit).count();
    let mark = if digits == 0 {
        body.starts_with(['-', '*', '+']).then_some(1)
    } else {
        (digits < 10 && body[digits..].starts_with(['.', ')'])).then_some(digits + 1)
    }?;
    let rest = &body[mark..];
    let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    (spaces > 0 || rest.is_empty()).then_some(lead + mark + spaces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_and_headings() {
        let text = "---\r\na: 1\r\n---\r\n# T #\r\n```rust\r\n# no\r\n~~~\r\n```\r\nx";
        let code: Vec<bool> = lines(text).iter().map(|l| l.code).collect();
        assert_eq!(code, [true, true, true, false, true, true, true, true, false]);
        assert_eq!(heading("## a b ##"), Some((2, "a b")));
        assert_eq!(heading("# C#"), Some((1, "C#")));
        assert_eq!(heading("#x"), None);
        assert_eq!(heading("#"), Some((1, "")));
        let list = lines("Title\n===\n- a\n---\n");
        assert_eq!((underline(&list, 0), underline(&list, 2)), (Some(1), None));
        assert_eq!(
            (marker("  - a"), marker("12) a"), marker("-a"), marker("é")),
            (Some(4), Some(4), None, None)
        );
    }
}
