use crate::scan::{Change, Line, heading, lines, marker, underline};

struct Level {
    indent: usize,
    content: usize,
    kind: char,
    next: u64,
    shift: isize,
}

pub fn renumber(text: &str, wanted: impl Fn(usize) -> bool) -> Vec<Change> {
    let mut levels: Vec<Level> = Vec::new();
    let mut changes = Vec::new();
    let mut blank = false;
    for (index, line) in lines(text).iter().enumerate() {
        if line.is_blank() {
            blank = true;
            continue;
        }
        let body = line.text.trim_start_matches(' ');
        let indent = line.text.len() - body.len();
        let mark = marker(line.text).filter(|_| !line.code);
        let digits = body.bytes().take_while(u8::is_ascii_digit).count();
        let kind = if digits > 0 {
            body[digits..].chars().next()
        } else {
            body.chars().next()
        };
        let kind = kind.unwrap_or_default();
        while let Some(top) = levels.last() {
            let nested = indent >= top.content || (mark.is_some() && indent > top.indent && kind != top.kind);
            let sibling = mark.is_some() && indent >= top.indent;
            let lazy = mark.is_none() && !blank && heading(line.text).is_none() && !line.code;
            if nested || sibling || lazy {
                break;
            }
            levels.pop();
        }
        blank = false;
        let own = levels
            .last()
            .is_some_and(|top| mark.is_some() && indent < top.content && !(indent > top.indent && kind != top.kind));
        let outer = &levels[..levels.len() - usize::from(own)];
        let shift: isize = outer
            .iter()
            .filter(|level| indent > level.indent)
            .map(|level| level.shift)
            .sum();
        let moved = if wanted(index) {
            indent.saturating_add_signed(shift)
        } else {
            indent
        };
        let Some(content) = mark else {
            if moved != indent {
                changes.push((line.start..line.start + indent, " ".repeat(moved)));
            }
            continue;
        };
        let number = body[..digits].parse::<u64>().unwrap_or(0);
        let previous = if own { levels.pop() } else { None };
        let right = previous
            .filter(|level| level.kind == kind)
            .map_or(number, |level| level.next);
        let new = if digits > 0 { right.to_string() } else { String::new() };
        let new = if wanted(index) && right != number {
            new
        } else {
            body[..digits].to_owned()
        };
        levels.push(Level {
            indent,
            content,
            kind,
            next: right.saturating_add(1),
            shift: new.len() as isize - digits as isize,
        });
        if moved != indent || new != body[..digits] {
            changes.push((
                line.start..line.start + indent + digits,
                format!("{}{new}", " ".repeat(moved)),
            ));
        }
    }
    changes
}

pub fn change_heading(text: &str, chosen: &[usize], deeper: bool) -> Vec<Change> {
    let lines = lines(text);
    let shift = |level: usize| if deeper { (level + 1).min(6) } else { level - 1 };
    let make = |level: usize, title: &str| {
        let space = if level > 0 && !title.is_empty() { " " } else { "" };
        format!("{}{space}{title}", "#".repeat(level))
    };
    let mut changes = Vec::new();
    for index in chosen {
        let Some(line) = lines.get(*index).filter(|line| !line.code && !line.is_blank()) else {
            continue;
        };
        if index
            .checked_sub(1)
            .is_some_and(|above| underline(&lines, above).is_some())
        {
            continue;
        }
        let (range, new) = if let Some((level, title)) = heading(line.text) {
            (line.range(), make(shift(level), title))
        } else if let Some(level) = underline(&lines, *index) {
            let range = line.start..lines[index + 1].range().end;
            (range, make(shift(level), line.text.trim()))
        } else if deeper {
            (line.range(), make(1, line.text.trim()))
        } else {
            continue;
        };
        changes.push((range, new));
    }
    changes
}

fn checkbox(line: &Line) -> Option<(usize, bool)> {
    let at = marker(line.text)?;
    let rest = &line.text[at..];
    let checked = rest.starts_with("[x]") || rest.starts_with("[X]");
    (checked || rest.starts_with("[ ]")).then_some((line.start + at + 1, checked))
}

pub fn toggle_task(text: &str, chosen: &[usize]) -> Vec<Change> {
    let lines = lines(text);
    let usable = |line: &&Line| !line.code && (!line.is_blank() || chosen.len() == 1);
    let chosen: Vec<&Line> = chosen
        .iter()
        .filter_map(|index| lines.get(*index))
        .filter(usable)
        .collect();
    let boxes: Vec<_> = chosen.iter().map(|line| checkbox(line)).collect();
    let all_boxes = boxes.iter().all(Option::is_some);
    let all_checked = boxes.iter().flatten().all(|(_, checked)| *checked);
    let mut changes = Vec::new();
    for (line, found) in chosen.into_iter().zip(boxes) {
        changes.push(match found {
            Some((at, _)) if all_boxes => (at..at + 1, if all_checked { " " } else { "x" }.into()),
            Some(_) => continue,
            None => match marker(line.text) {
                Some(at) if line.text[..at].ends_with([' ', '\t']) => (line.start + at..line.start + at, "[ ] ".into()),
                Some(at) => (line.start + at..line.start + at, " [ ] ".into()),
                None => {
                    let at = line.start + line.text.len() - line.text.trim_start().len();
                    (at..at, "- [ ] ".into())
                }
            },
        });
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, changes: Vec<Change>) -> String {
        let mut result = text.to_owned();
        for (range, new) in changes.into_iter().rev() {
            result.replace_range(range, &new);
        }
        result
    }

    fn numbered(text: &str) -> String {
        apply(text, renumber(text, |_| true))
    }

    #[test]
    fn lists() {
        assert_eq!(numbered("1. a\n1. b\n\n1. c\n"), "1. a\n2. b\n\n3. c\n");
        assert_eq!(
            numbered("3. a\n   1. x\n   5. y\n9. b\ntext\n\nend\n\n7. z"),
            "3. a\n   1. x\n   2. y\n4. b\ntext\n\nend\n\n7. z"
        );
        assert_eq!(numbered("1. a\n  - b\n1. c"), "1. a\n  - b\n2. c");
        assert_eq!(numbered("1) a\n1. b\n1. c"), "1) a\n1. b\n2. c");
        assert_eq!(numbered("```\n1. a\n1. b\n```\n"), "```\n1. a\n1. b\n```\n");
        assert_eq!(
            numbered("9. a\n9. b\n   - c\n\n   ```\n   1. x\n   ```\n"),
            "9. a\n10. b\n    - c\n\n    ```\n    1. x\n    ```\n"
        );
        assert_eq!(
            apply("1. a\n1. b\n1. c", renumber("1. a\n1. b\n1. c", |line| line == 2)),
            "1. a\n1. b\n3. c"
        );
    }

    #[test]
    fn headings_and_tasks() {
        let text = "# a\nb\n==\nc\n";
        assert_eq!(
            apply(text, change_heading(text, &[0, 1, 2, 3], true)),
            "## a\n## b\n# c\n"
        );
        assert_eq!(apply(text, change_heading(text, &[0, 1, 3], false)), "a\nb\nc\n");
        let text = "- a\nb\n- [x] c";
        let once = apply(text, toggle_task(text, &[0, 1, 2]));
        assert_eq!(once, "- [ ] a\n- [ ] b\n- [x] c");
        let twice = apply(&once, toggle_task(&once, &[0, 1, 2]));
        assert_eq!(twice, "- [x] a\n- [x] b\n- [x] c");
        assert_eq!(apply(&twice, toggle_task(&twice, &[0])), "- [ ] a\n- [x] b\n- [x] c");
        assert_eq!(apply("", toggle_task("", &[0])), "");
    }
}
