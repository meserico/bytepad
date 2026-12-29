use std::borrow::Cow;
use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};

pub fn arrange(text: &str) -> Cow<'_, str> {
    if !text.chars().any(is_right_to_left) || text.chars().all(is_word) {
        return Cow::Borrowed(text);
    }
    let info = BidiInfo::new(text, Some(Level::rtl()));
    let mut out = String::with_capacity(text.len());
    for paragraph in &info.paragraphs {
        let (levels, runs) = info.visual_runs(paragraph, paragraph.range.clone());
        for run in runs {
            let content = &text[run.clone()];
            if levels[run.start].is_ltr() {
                out.push_str(content);
            } else {
                push_right_to_left(content, &mut out);
            }
        }
    }
    Cow::Owned(out)
}

fn is_right_to_left(c: char) -> bool {
    matches!(bidi_class(c), BidiClass::R | BidiClass::AL)
}

fn is_word(c: char) -> bool {
    let digit = matches!(bidi_class(c), BidiClass::AN | BidiClass::EN);
    is_right_to_left(c)
        || matches!(bidi_class(c), BidiClass::NSM | BidiClass::BN)
        || ('\u{600}'..='\u{6FF}').contains(&c) && !digit
}

fn push_right_to_left(run: &str, out: &mut String) {
    let mut end = run.len();
    while let Some(last) = run[..end].chars().next_back() {
        if !is_word(last) {
            out.push(mirror(last));
            end -= last.len_utf8();
            continue;
        }
        let start = run[..end]
            .char_indices()
            .rev()
            .take_while(|(_, c)| is_word(*c))
            .last()
            .map_or(0, |(at, _)| at);
        out.push_str(&run[start..end]);
        end = start;
    }
}

fn mirror(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        '“' => '”',
        '”' => '“',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_text_runs_from_right_to_left() {
        assert_eq!(arrange("plain"), "plain");
        assert_eq!(arrange("אב"), "אב");
        assert_eq!(arrange("אב גד"), "גד אב");
        assert_eq!(arrange("אב abc גד"), "גד abc אב");
        assert_eq!(arrange("אב (UTF-8)…"), "…(UTF-8) אב");
        assert_eq!(arrange("אב: 12, גד: 3"), "3 :גד ,12 :אב");
    }
}
