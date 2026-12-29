use crate::{
    shared::{char_width, indent_of, width_from},
    syntax::Comment,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    Ascii,
    Single,
    Double,
    Stars,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Options {
    pub style: Style,
    pub title: bool,
    pub width: usize,
    pub align: Align,
    pub tab: usize,
}

struct Frame {
    corners: [char; 4],
    horizontal: char,
    vertical: char,
}

const FRAMES: [(Style, Frame); 5] = [
    (Style::Ascii, frame(['+', '+', '+', '+'], '-', '|')),
    (Style::Ascii, frame(['+', '+', '+', '+'], '=', '|')),
    (Style::Single, frame(['┌', '┐', '└', '┘'], '─', '│')),
    (Style::Double, frame(['╔', '╗', '╚', '╝'], '═', '║')),
    (Style::Stars, frame(['*', '*', '*', '*'], '*', '*')),
];

const fn frame(corners: [char; 4], horizontal: char, vertical: char) -> Frame {
    Frame {
        corners,
        horizontal,
        vertical,
    }
}

fn frame_of(style: Style, comment: Comment) -> &'static Frame {
    let index = match style {
        Style::Ascii if comment.close.contains("--") => 1,
        Style::Ascii => 0,
        Style::Single => 2,
        Style::Double => 3,
        Style::Stars => 4,
    };
    &FRAMES[index].1
}

fn width(text: &str) -> usize {
    width_from(text, 0, 4)
}

fn repeat(c: char, count: usize) -> String {
    std::iter::repeat_n(c, count).collect()
}

fn decorate(indent: &str, comment: Comment, body: &str) -> String {
    let gap = if comment.close.is_empty() { "" } else { " " };
    format!("{indent}{} {body}{gap}{}", comment.open, comment.close)
}

fn overhead(indent: &str, comment: Comment, tab: usize) -> usize {
    let close = if comment.close.is_empty() {
        0
    } else {
        comment.close.len() + 1
    };
    width_from(indent, 0, tab) + comment.open.len() + 1 + close
}

pub fn wrap_words(text: &str, limit: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let (mut line, mut used) = (String::new(), 0);
    for word in text.split_whitespace() {
        let size = width(word);
        if used > 0 && used + 1 + size > limit {
            lines.push(std::mem::take(&mut line));
            used = 0;
        }
        if used > 0 {
            line.push(' ');
            used += 1;
        }
        line.push_str(word);
        used += size;
    }
    if used > 0 || lines.is_empty() {
        lines.push(line);
    }
    lines
}

pub fn draw(texts: &[String], indent: &str, comment: Comment, options: Options) -> Vec<String> {
    let frame = frame_of(options.style, comment);
    let around = overhead(indent, comment, options.tab);
    if options.title {
        return title(texts, indent, comment, options, frame, around);
    }
    let room = options.width.saturating_sub(around + 4);
    let mut rows = Vec::new();
    for text in texts {
        let text = text.replace('\t', "    ");
        if options.width == 0 || width(&text) <= room {
            rows.push(text);
        } else {
            rows.extend(wrap_words(&text, room.max(1)));
        }
    }
    let widest = rows.iter().map(|row| width(row)).max().unwrap_or(0);
    let inner = widest.max(room);
    let border = |left: char, right: char| {
        decorate(
            indent,
            comment,
            &format!("{left}{}{right}", repeat(frame.horizontal, inner + 2)),
        )
    };
    let [top_left, top_right, bottom_left, bottom_right] = frame.corners;
    let mut out = vec![border(top_left, top_right)];
    for row in &rows {
        let free = inner - width(row);
        let left = match options.align {
            Align::Left => 0,
            Align::Center => free / 2,
            Align::Right => free,
        };
        let side = frame.vertical;
        let body = format!("{side} {}{row}{} {side}", repeat(' ', left), repeat(' ', free - left));
        out.push(decorate(indent, comment, &body));
    }
    out.push(border(bottom_left, bottom_right));
    out
}

fn title(
    texts: &[String],
    indent: &str,
    comment: Comment,
    options: Options,
    frame: &Frame,
    around: usize,
) -> Vec<String> {
    let line = frame.horizontal;
    let rows = texts.iter().filter(|text| !text.trim().is_empty()).map(|text| {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let free = options.width.saturating_sub(around + width(&text) + 2).max(6);
        let left = match options.align {
            Align::Left => 3,
            Align::Center => free / 2,
            Align::Right => free - 3,
        };
        decorate(
            indent,
            comment,
            &format!("{} {text} {}", repeat(line, left), repeat(line, free - left)),
        )
    });
    rows.collect()
}

pub fn separator(indent: &str, comment: Comment, line: char, column: usize, tab: usize) -> String {
    let line = if line == '-' && comment.close.contains("--") {
        '='
    } else {
        line
    };
    let size = char_width(line).max(1);
    let count = column.saturating_sub(overhead(indent, comment, tab)) / size;
    decorate(indent, comment, &repeat(line, count.max(3)))
}

pub fn uncomment(line: &str, comment: Comment) -> Option<&str> {
    let body = line.trim().strip_prefix(comment.open)?;
    let body = body.strip_suffix(comment.close)?;
    let body = body.strip_prefix(' ').unwrap_or(body);
    Some(if comment.close.is_empty() {
        body
    } else {
        body.strip_suffix(' ').unwrap_or(body)
    })
}

#[derive(Clone, PartialEq, Debug)]
pub enum Part {
    Border,
    Row(String),
    Title(String),
}

pub fn read(line: &str, comment: Comment) -> Option<(Style, Part)> {
    let body = uncomment(line, comment)?.trim();
    let first = body.chars().next()?;
    let last = body.chars().next_back()?;
    let count = body.chars().count();
    for (style, frame) in &FRAMES {
        let is_line = |c: char| c == frame.horizontal;
        let middle = body.strip_prefix(first).and_then(|rest| rest.strip_suffix(last));
        if count >= 4
            && frame.corners.contains(&first)
            && frame.corners.contains(&last)
            && middle.is_some_and(|middle| middle.chars().all(is_line))
        {
            return Some((*style, Part::Border));
        }
        if count >= 2 && first == frame.vertical && last == frame.vertical {
            let text = middle.unwrap_or("");
            let spaced = text.is_empty() || text.starts_with(' ') && text.ends_with(' ');
            if spaced {
                let text = text.strip_prefix(' ').unwrap_or(text).trim_end();
                return Some((*style, Part::Row(text.to_owned())));
            }
        }
        let text = body.trim_matches(is_line);
        let edges = body.len() - text.len();
        let framed = body.starts_with(&repeat(frame.horizontal, 3)) && body.ends_with(&repeat(frame.horizontal, 3));
        if framed && edges > 0 && text.starts_with(' ') && text.ends_with(' ') && !text.trim().is_empty() {
            return Some((*style, Part::Title(text.trim().to_owned())));
        }
    }
    None
}

pub struct Existing {
    pub lines: std::ops::Range<usize>,
    pub style: Style,
    pub title: bool,
    pub width: usize,
    pub texts: Vec<String>,
}

pub fn existing(lines: &[&str], at: usize, comment: Comment, tab: usize) -> Option<Existing> {
    let part = |index: usize| lines.get(index).and_then(|line| read(line, comment));
    let (style, here) = part(at)?;
    let size = |index: usize| width_from(lines[index].trim_end(), 0, tab);
    if let Part::Title(text) = here {
        return Some(Existing {
            lines: at..at + 1,
            style,
            title: true,
            width: size(at),
            texts: vec![text],
        });
    }
    let is_border = |index: usize| matches!(part(index), Some((_, Part::Border)));
    let is_row = |index: usize| matches!(part(index), Some((_, Part::Row(_))));
    let opens = here == Part::Border && (is_row(at + 1) || at == 0 || !is_row(at - 1));
    let mut first = at;
    while !opens && first > 0 {
        first -= 1;
        if is_border(first) {
            break;
        }
        if !is_row(first) {
            return None;
        }
    }
    let mut last = first + 1;
    while is_row(last) {
        last += 1;
    }
    if !is_border(first) || !is_border(last) || at > last {
        return None;
    }
    let texts = (first + 1..last).filter_map(|index| match part(index) {
        Some((_, Part::Row(text))) => Some(text),
        _ => None,
    });
    Some(Existing {
        lines: first..last + 1,
        style: part(first)?.0,
        title: false,
        width: size(first),
        texts: unindented(texts.collect()),
    })
}

fn unindented(mut texts: Vec<String>) -> Vec<String> {
    let filled = texts.iter().filter(|text| !text.is_empty());
    let shift = filled.map(|text| indent_of(text).len()).min().unwrap_or(0);
    texts
        .iter_mut()
        .for_each(|text| *text = text.get(shift..).unwrap_or("").to_owned());
    texts
}

pub fn damaged(lines: &[&str], at: usize, comment: Comment, tab: usize) -> Option<Existing> {
    let border = |index: usize| match lines.get(index).and_then(|line| read(line, comment)) {
        Some((style, Part::Border)) => Some(style),
        _ => None,
    };
    let inside = |index: usize| {
        let commented = lines
            .get(index)
            .is_some_and(|line| line.trim_start().starts_with(comment.open));
        commented && border(index).is_none()
    };
    let mut first = at;
    while inside(first) && first > 0 {
        first -= 1;
    }
    if at > 0 && first == at && !inside(at + 1) {
        first -= 1;
        while inside(first) && first > 0 {
            first -= 1;
        }
    }
    let style = border(first)?;
    let mut last = first + 1;
    while inside(last) {
        last += 1;
    }
    if last == first + 1 || border(last) != Some(style) || at > last {
        return None;
    }
    let vertical = FRAMES.iter().find(|(known, _)| *known == style)?.1.vertical;
    let texts = lines[first + 1..last].iter().map(|line| {
        let line = line.trim();
        let body = line.strip_prefix(comment.open).unwrap_or(line);
        let body = body.strip_suffix(comment.close).unwrap_or(body).trim();
        let framed = body.starts_with(vertical);
        let body = body.strip_prefix(vertical).unwrap_or(body);
        let body = body.strip_suffix(vertical).filter(|_| framed).unwrap_or(body);
        body.strip_prefix(' ').unwrap_or(body).trim_end().to_owned()
    });
    Some(Existing {
        lines: first..last + 1,
        style,
        title: false,
        width: width_from(lines[first].trim_end(), 0, tab),
        texts: unindented(texts.collect()),
    })
}

fn lead(line: &str, comment: Comment) -> usize {
    let mut at = indent_of(line).len();
    let rest = &line[at..];
    let token = [comment.open, "//", "* "]
        .into_iter()
        .find(|token| rest.starts_with(token) || rest == "*");
    if comment.close.is_empty() || token != Some(comment.open) {
        at += token.map_or(0, |token| token.len().min(rest.len()));
        if token.is_some_and(|token| token != "* ") {
            at += line[at..]
                .bytes()
                .take_while(|b| matches!(b, b'/' | b'!' | b'#' | b';' | b'%'))
                .count();
        }
    }
    at + indent_of(&line[at..]).len()
}

fn bullet(text: &str) -> usize {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let mark = match text.as_bytes().get(digits) {
        Some(b'-' | b'*' | b'+') if digits == 0 => 1,
        Some(b'.' | b')') if digits > 0 && digits < 4 => digits + 1,
        _ => return 0,
    };
    if text[mark..].starts_with(' ') { mark + 1 } else { 0 }
}

pub fn is_comment(line: &str, comment: Comment) -> bool {
    let text = line.trim_start();
    text.starts_with(comment.open) || text.starts_with("//") || text.starts_with("* ") || text == "*"
}

pub fn reflow(lines: &[&str], comment: Comment, column: usize, tab: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let start = lead(line, comment);
        let prefix = &line[..start];
        let mut words = line[start..].trim_end().to_owned();
        index += 1;
        let keep = words.is_empty() || comment.close.len() > 1 && line.contains(comment.close);
        if keep || read(line, comment).is_some() {
            out.push(line.trim_end().to_owned());
            continue;
        }
        let hang = bullet(&words);
        while let Some(next) = lines.get(index) {
            let from = lead(next, comment);
            let text = next[from..].trim_end();
            let marker = |line: &str| line.trim().to_owned();
            let same =
                marker(&next[..from]) == marker(prefix) || hang > 0 && next[..from].starts_with(prefix.trim_end());
            if text.is_empty() || !same || bullet(text) > 0 || next.contains("*/") || read(next, comment).is_some() {
                break;
            }
            words.push(' ');
            words.push_str(text);
            index += 1;
        }
        let used = width_from(prefix, 0, tab);
        let rest = column.saturating_sub(used + hang).max(10);
        let (mark, body) = words.split_at(hang);
        for (number, text) in wrap_words(body, rest).into_iter().enumerate() {
            let hanging = repeat(' ', hang);
            out.push(format!("{prefix}{}{text}", if number == 0 { mark } else { &hanging }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::comment_of;

    fn options(style: Style, width: usize, align: Align) -> Options {
        Options {
            style,
            title: false,
            width,
            align,
            tab: 4,
        }
    }

    fn texts(list: &[&str]) -> Vec<String> {
        list.iter().map(|text| (*text).to_owned()).collect()
    }

    #[test]
    fn draws_and_reads_back() {
        let rust = comment_of("rust");
        let drawn = draw(
            &texts(&["Hi", "日本 x"]),
            "  ",
            rust,
            options(Style::Ascii, 0, Align::Center),
        );
        assert_eq!(
            drawn,
            [
                "  // +--------+",
                "  // |   Hi   |",
                "  // | 日本 x |",
                "  // +--------+"
            ]
        );
        for language in ["rust", "css", "html", "python", "ocaml", "batch", "text"] {
            for style in [Style::Ascii, Style::Single, Style::Double, Style::Stars] {
                for align in [Align::Left, Align::Center, Align::Right] {
                    let comment = comment_of(language);
                    let drawn = draw(
                        &texts(&["One", "", "  two è"]),
                        "\t",
                        comment,
                        options(style, 40, align),
                    );
                    let lines: Vec<&str> = drawn.iter().map(String::as_str).collect();
                    assert!(lines.iter().all(|line| width_from(line, 0, 4) == 40), "{drawn:?}");
                    for at in 0..lines.len() {
                        let found = existing(&lines, at, comment, 4).unwrap();
                        assert_eq!((found.lines, found.style, found.width), (0..5, style, 40));
                        if align == Align::Left {
                            assert_eq!(found.texts, ["One", "", "  two è"]);
                        }
                    }
                }
            }
        }
        let html = draw(
            &texts(&["a"]),
            "",
            comment_of("html"),
            options(Style::Ascii, 0, Align::Left),
        );
        assert_eq!(html[0], "<!-- +===+ -->");
    }

    #[test]
    fn titles_separators_and_long_text() {
        let comment = comment_of("python");
        let title = Options {
            title: true,
            ..options(Style::Ascii, 20, Align::Left)
        };
        let drawn = draw(&texts(&["Main  part"]), "", comment, title);
        assert_eq!(drawn, ["# --- Main part ----"]);
        assert_eq!(existing(&[&drawn[0]], 0, comment, 4).unwrap().texts, ["Main part"]);
        assert_eq!(separator("  ", comment, '=', 10, 4), "  # ======");
        assert_eq!(separator("", comment_of("css"), '-', 10, 4), "/* ---- */");
        let drawn = draw(
            &texts(&["one two three"]),
            "",
            comment,
            options(Style::Stars, 14, Align::Left),
        );
        assert_eq!(drawn[1], "# * one two  *");
        assert_eq!(existing(&["# text", "x", ""], 1, comment, 4).map(|b| b.lines), None);
    }

    #[test]
    fn repairs_an_edited_box() {
        let comment = comment_of("c");
        let lines = [
            "// +----+",
            "// | a longer text |",
            "// | b",
            "// new",
            "// +----+",
            "x",
        ];
        for at in 0..5 {
            let found = damaged(&lines, at, comment, 4).unwrap();
            assert_eq!((found.lines, found.width), (0..5, 9));
            assert_eq!(found.texts, ["a longer text", "b", "new"]);
        }
        for at in 0..3 {
            assert!(damaged(&["// a", "// +--+", "b"], at, comment, 4).is_none());
        }
        assert!(damaged(&[], 0, comment, 4).is_none());
    }

    #[test]
    fn two_boxes_in_a_row_stay_apart() {
        let comment = comment_of("c");
        let mut drawn = draw(&texts(&["a"]), "", comment, options(Style::Single, 0, Align::Left));
        drawn.extend(draw(
            &texts(&["b"]),
            "",
            comment,
            options(Style::Double, 0, Align::Left),
        ));
        let lines: Vec<&str> = drawn.iter().map(String::as_str).collect();
        let ranges: Vec<_> = (0..6)
            .map(|at| existing(&lines, at, comment, 4).unwrap().lines.start)
            .collect();
        assert_eq!(ranges, [0, 0, 0, 3, 3, 3]);
    }

    #[test]
    fn wraps_paragraphs() {
        let rust = comment_of("rust");
        let lines = [
            "  /// one two three four",
            "  /// five",
            "  ///",
            "  /// - item number one",
            "  ///   goes on",
        ];
        assert_eq!(
            reflow(&lines, rust, 18, 4),
            [
                "  /// one two",
                "  /// three four",
                "  /// five",
                "  ///",
                "  /// - item",
                "  ///   number one",
                "  ///   goes on"
            ]
        );
        assert_eq!(
            reflow(&["/*", " * aa bb", " * cc", " */"], rust, 80, 4),
            ["/*", " * aa bb cc", " */"]
        );
        assert_eq!(
            reflow(&["# a", "", "# b"], comment_of("python"), 80, 4),
            ["# a", "", "# b"]
        );
        for odd in ["", " ", "*", "* ", "/*", "é", "-", "1."] {
            reflow(&[odd, odd], rust, 0, 0);
            reflow(&[odd, odd], comment_of("html"), 5, 4);
            read(odd, rust);
        }
    }
}
