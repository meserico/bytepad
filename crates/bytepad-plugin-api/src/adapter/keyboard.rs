use super::context::{CharClass, Context, ordered};
use super::done;
use super::selection::selected_text;
use crate::commands::HostCommand;
use crate::protocol::{Reply, Request};
use crate::sci;

#[derive(Clone, Copy)]
enum Motion {
    CharLeft,
    CharRight,
    LineUp,
    LineDown,
    PageUp,
    PageDown,
    ParagraphUp,
    ParagraphDown,
    WordLeft,
    WordRight,
    WordRightEnd,
    Home,
    SmartHome,
    LineEnd,
    DocumentStart,
    DocumentEnd,
}

fn motion(message: u32) -> Option<(Motion, bool)> {
    Some(match message {
        sci::CHAR_LEFT => (Motion::CharLeft, false),
        sci::CHAR_LEFT_EXTEND => (Motion::CharLeft, true),
        sci::CHAR_RIGHT => (Motion::CharRight, false),
        sci::CHAR_RIGHT_EXTEND => (Motion::CharRight, true),
        sci::LINE_UP => (Motion::LineUp, false),
        sci::LINE_UP_EXTEND => (Motion::LineUp, true),
        sci::LINE_DOWN => (Motion::LineDown, false),
        sci::LINE_DOWN_EXTEND => (Motion::LineDown, true),
        sci::PAGE_UP | sci::STUTTERED_PAGE_UP => (Motion::PageUp, false),
        sci::PAGE_UP_EXTEND | sci::STUTTERED_PAGE_UP_EXTEND => (Motion::PageUp, true),
        sci::PAGE_DOWN | sci::STUTTERED_PAGE_DOWN => (Motion::PageDown, false),
        sci::PAGE_DOWN_EXTEND | sci::STUTTERED_PAGE_DOWN_EXTEND => (Motion::PageDown, true),
        sci::PARA_UP => (Motion::ParagraphUp, false),
        sci::PARA_UP_EXTEND => (Motion::ParagraphUp, true),
        sci::PARA_DOWN => (Motion::ParagraphDown, false),
        sci::PARA_DOWN_EXTEND => (Motion::ParagraphDown, true),
        sci::WORD_LEFT | sci::WORD_PART_LEFT => (Motion::WordLeft, false),
        sci::WORD_LEFT_EXTEND | sci::WORD_PART_LEFT_EXTEND => (Motion::WordLeft, true),
        sci::WORD_RIGHT | sci::WORD_PART_RIGHT => (Motion::WordRight, false),
        sci::WORD_RIGHT_EXTEND | sci::WORD_PART_RIGHT_EXTEND => (Motion::WordRight, true),
        sci::WORD_RIGHT_END => (Motion::WordRightEnd, false),
        sci::WORD_RIGHT_END_EXTEND => (Motion::WordRightEnd, true),
        sci::HOME | sci::HOME_DISPLAY | sci::HOME_WRAP => (Motion::Home, false),
        sci::HOME_EXTEND | sci::HOME_DISPLAY_EXTEND | sci::HOME_WRAP_EXTEND => (Motion::Home, true),
        sci::VC_HOME | sci::VC_HOME_WRAP | sci::VC_HOME_DISPLAY => (Motion::SmartHome, false),
        sci::VC_HOME_EXTEND | sci::VC_HOME_WRAP_EXTEND | sci::VC_HOME_DISPLAY_EXTEND => {
            (Motion::SmartHome, true)
        }
        sci::LINE_END | sci::LINE_END_DISPLAY | sci::LINE_END_WRAP => (Motion::LineEnd, false),
        sci::LINE_END_EXTEND | sci::LINE_END_DISPLAY_EXTEND | sci::LINE_END_WRAP_EXTEND => {
            (Motion::LineEnd, true)
        }
        sci::DOCUMENT_START => (Motion::DocumentStart, false),
        sci::DOCUMENT_START_EXTEND => (Motion::DocumentStart, true),
        sci::DOCUMENT_END => (Motion::DocumentEnd, false),
        sci::DOCUMENT_END_EXTEND => (Motion::DocumentEnd, true),
        _ => return None,
    })
}

fn delegated(message: u32) -> Option<HostCommand> {
    Some(match message {
        sci::LINE_TRANSPOSE => HostCommand::TransposeLine,
        sci::LINE_REVERSE => HostCommand::ReverseLines,
        sci::LINE_DUPLICATE | sci::SELECTION_DUPLICATE => HostCommand::DuplicateLine,
        sci::MOVE_SELECTED_LINES_UP => HostCommand::MoveLineUp,
        sci::MOVE_SELECTED_LINES_DOWN => HostCommand::MoveLineDown,
        sci::LINES_JOIN => HostCommand::JoinLines,
        sci::LINES_SPLIT => HostCommand::SplitLines,
        sci::TAB | sci::LINE_INDENT => HostCommand::Indent,
        sci::BACK_TAB | sci::LINE_DEDENT => HostCommand::Unindent,
        sci::MULTIPLE_SELECT_ADD_NEXT => HostCommand::SelectNextOccurrence,
        sci::MULTIPLE_SELECT_ADD_EACH => HostCommand::SelectAllOccurrences,
        _ => return None,
    })
}

pub fn handle(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    if let Some((motion, extend)) = motion(request.message) {
        let (mut selections, main) = cx.selections();
        for selection in &mut selections {
            let caret = target(cx, motion, *selection, extend);
            *selection = (if extend { selection.0 } else { caret }, caret);
        }
        cx.select_all(selections, main);
        cx.port.scroll_to_caret(cx.view);
        return done();
    }
    if request.message == sci::TAB && cx.selections().0.iter().all(|(a, c)| a == c) {
        insert_tab(cx);
        return done();
    }
    if let Some(command) = delegated(request.message) {
        cx.port.run_command(command);
        cx.state.revision += 1;
        return done();
    }
    match request.message {
        sci::COPY => copy(cx, selected_text(cx)),
        sci::COPY_ALLOW_LINE => {
            let text = match selected_text(cx) {
                text if text.is_empty() => cx.text(caret_lines(cx)),
                text => text,
            };
            copy(cx, text);
        }
        sci::CUT => {
            copy(cx, selected_text(cx));
            cx.replace_selections(|_| String::new());
        }
        sci::PASTE => {
            if let Some(text) = cx.port.clipboard() {
                cx.replace_selections(|_| text.clone());
                cx.port.scroll_to_caret(cx.view);
            }
        }
        sci::CAN_PASTE => {
            let available = !cx.port.read_only(cx.view)
                && cx.port.clipboard().is_some_and(|text| !text.is_empty());
            return super::flag(available);
        }
        sci::COPY_RANGE => {
            let text = cx.text(cx.position(request.wparam)..cx.position(request.lparam));
            copy(cx, text);
        }
        sci::COPY_TEXT => copy(cx, String::from_utf8_lossy(&request.text).into_owned()),
        sci::CLEAR => delete(cx, Motion::CharRight),
        sci::DELETE_BACK | sci::DELETE_BACK_NOT_LINE => delete(cx, Motion::CharLeft),
        sci::DEL_WORD_LEFT => delete(cx, Motion::WordLeft),
        sci::DEL_WORD_RIGHT => delete(cx, Motion::WordRight),
        sci::DEL_WORD_RIGHT_END => delete(cx, Motion::WordRightEnd),
        sci::DEL_LINE_LEFT => delete(cx, Motion::Home),
        sci::DEL_LINE_RIGHT => delete(cx, Motion::LineEnd),
        sci::NEW_LINE => {
            let eol = cx.port.eol(cx.view).as_str();
            cx.replace_selections(|_| eol.to_owned());
        }
        sci::FORM_FEED => cx.replace_selections(|_| "\u{c}".to_owned()),
        sci::UPPER_CASE => change_case(cx, str::to_uppercase),
        sci::LOWER_CASE => change_case(cx, str::to_lowercase),
        sci::LINE_COPY => copy(cx, cx.text(caret_lines(cx))),
        sci::LINE_CUT | sci::LINE_DELETE => {
            let lines = caret_lines(cx);
            if request.message == sci::LINE_CUT {
                copy(cx, cx.text(lines.clone()));
            }
            let start = lines.start;
            if cx.edit(lines, "") {
                cx.go_to(cx.position(start as i64));
            }
        }
        sci::CUT_ALLOW_LINE => {
            let message = if selected_text(cx).is_empty() {
                sci::LINE_CUT
            } else {
                sci::CUT
            };
            let nested = Request {
                message,
                ..Request::default()
            };
            return handle(cx, &nested);
        }
        sci::EDIT_TOGGLE_OVERTYPE => {
            let overtype = cx.port.overtype(cx.view);
            cx.port.set_overtype(cx.view, !overtype);
        }
        sci::CANCEL => {
            cx.port.cancel_completion(cx.view);
            cx.port.cancel_call_tip(cx.view);
            let (anchor, caret) = cx.main_selection();
            cx.select(anchor, caret);
        }
        _ => return None,
    }
    done()
}

fn copy(cx: &mut Context<'_>, text: String) {
    if !text.is_empty() {
        cx.port.set_clipboard(text);
    }
}

fn insert_tab(cx: &mut Context<'_>) {
    let width = cx.tab_width();
    let text = if cx.port.use_tabs(cx.view) {
        "\t".to_owned()
    } else {
        " ".repeat(width - cx.column(cx.main_selection().1) % width)
    };
    cx.replace_selections(|_| text.clone());
}

fn change_case(cx: &mut Context<'_>, change: impl Fn(&str) -> String) {
    let (anchor, caret) = cx.main_selection();
    let changed = change(&cx.text(ordered(anchor, caret)));
    let start = anchor.min(caret);
    let single = cx.selections().0.len() == 1;
    let length = changed.len();
    cx.replace_selections(&change);
    if single && !cx.port.read_only(cx.view) {
        cx.select(start, start + length);
    }
}

fn delete(cx: &mut Context<'_>, motion: Motion) {
    let (mut selections, main) = cx.selections();
    for selection in &mut selections {
        if selection.0 == selection.1 {
            selection.1 = target(cx, motion, *selection, true);
        }
    }
    cx.select_all(selections, main);
    cx.replace_selections(|_| String::new());
}

fn caret_lines(cx: &Context<'_>) -> std::ops::Range<usize> {
    let (anchor, caret) = cx.main_selection();
    let first = cx.line_of(anchor.min(caret));
    let last = cx.line_of(anchor.max(caret));
    cx.line_start(first)..cx.line_start(last + 1)
}

fn target(cx: &Context<'_>, motion: Motion, selection: (usize, usize), extend: bool) -> usize {
    let (anchor, caret) = selection;
    let line = cx.line_of(caret);
    let last = cx.line_count() - 1;
    let page = cx.port.lines_on_screen(cx.view).max(1);
    let vertical = |to: usize| cx.position_at_column(to.min(last), cx.column(caret));
    let blank = |line: usize| {
        cx.text(cx.line_start(line)..cx.line_end(line))
            .trim()
            .is_empty()
    };
    match motion {
        Motion::CharLeft if !extend && anchor != caret => anchor.min(caret),
        Motion::CharRight if !extend && anchor != caret => anchor.max(caret),
        Motion::CharLeft => cx.step(caret, false),
        Motion::CharRight => cx.step(caret, true),
        Motion::LineUp if line == 0 => caret,
        Motion::LineUp => vertical(line - 1),
        Motion::LineDown => vertical(line + 1),
        Motion::PageUp => vertical(line.saturating_sub(page)),
        Motion::PageDown => vertical(line.saturating_add(page)),
        Motion::ParagraphUp => {
            let text = (0..line).rev().find(|&line| !blank(line));
            let start = text.map_or(0, |text| {
                (0..text)
                    .rev()
                    .find(|&line| blank(line))
                    .map_or(0, |line| line + 1)
            });
            cx.line_start(start)
        }
        Motion::ParagraphDown => {
            let gap = (line..=last).find(|&line| blank(line));
            gap.and_then(|gap| (gap..=last).find(|&line| !blank(line)))
                .map_or_else(|| cx.length(), |line| cx.line_start(line))
        }
        Motion::WordLeft => {
            let end = cx.skip_backward(caret, |c| cx.class(c) == CharClass::Space);
            if end == 0 {
                0
            } else {
                cx.word_start(end, false)
            }
        }
        Motion::WordRight => {
            let end = cx.word_end(caret, false);
            cx.skip_forward(end, |c| cx.class(c) == CharClass::Space)
        }
        Motion::WordRightEnd => {
            let start = cx.skip_forward(caret, |c| cx.class(c) == CharClass::Space);
            cx.word_end(start, false)
        }
        Motion::Home => cx.line_start(line),
        Motion::SmartHome => {
            let start = cx.line_start(line);
            let indent = cx
                .skip_forward(start, |c| matches!(c, ' ' | '\t'))
                .min(cx.line_end(line));
            if caret == indent { start } else { indent }
        }
        Motion::LineEnd => cx.line_end(line),
        Motion::DocumentStart => 0,
        Motion::DocumentEnd => cx.length(),
    }
}
