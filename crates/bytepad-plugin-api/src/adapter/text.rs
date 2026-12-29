use super::context::{Context, lossy};
use super::{done, flag, text_reply, value};
use crate::protocol::{Reply, Request};
use crate::sci;
use crate::types::Eol;

pub fn handle(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    let (w, l) = (request.wparam, request.lparam);
    let view = cx.view;
    match request.message {
        sci::GET_LENGTH | sci::GET_TEXT_LENGTH => value(cx.length()),
        sci::GET_LINE_COUNT => value(cx.line_count()),
        sci::GET_CHAR_AT => value(cx.byte(w) as i8),
        sci::GET_TEXT => {
            if l == 0 {
                return value(cx.length());
            }
            let end = cx.position(w);
            Some(Reply::data(cx.text(0..end)))
        }
        sci::SET_TEXT => {
            let text = lossy(&request.text);
            let end = cx.length();
            if cx.edit(0..end, &text) {
                cx.select(0, 0);
            }
            value(1)
        }
        sci::GET_LINE => {
            let Some(line) = cx.valid_line(w) else {
                return value(0);
            };
            let range = cx.line_start(line)..cx.line_start(line + 1);
            if l == 0 {
                return value(range.len());
            }
            Some(Reply::data(cx.text(range)))
        }
        sci::GET_CUR_LINE => {
            let caret = cx.main_selection().1;
            let line = cx.line_of(caret);
            let start = cx.line_start(line);
            let end = cx.line_start(line + 1);
            if l == 0 {
                return value(end - start);
            }
            let limit = usize::try_from(w).unwrap_or(0);
            let end = cx.position(start.saturating_add(limit).min(end) as i64);
            Some(Reply {
                value: (caret - start) as i64,
                data: cx.text(start..end).into_bytes(),
                ..Reply::default()
            })
        }
        sci::GET_TEXT_RANGE | sci::GET_TEXT_RANGE_FULL => {
            let start = cx.position(request.range.0);
            let end = cx.position_or_end(request.range.1);
            Some(Reply::data(cx.text(start..end)))
        }
        sci::GET_STYLED_TEXT | sci::GET_STYLED_TEXT_FULL => {
            let start = cx.position(request.range.0);
            let end = cx.position_or_end(request.range.1);
            let text = cx.text(start..end);
            let cells: Vec<u8> = text
                .bytes()
                .enumerate()
                .flat_map(|(offset, byte)| [byte, cx.port.style_at(view, start + offset)])
                .collect();
            Some(Reply::data(cells))
        }
        sci::GET_CHARACTER_POINTER => Some(Reply {
            value: cx.state.revision,
            data: if w == cx.state.revision {
                Vec::new()
            } else {
                cx.text(0..cx.length()).into_bytes()
            },
            ..Reply::default()
        }),
        sci::GET_GAP_POSITION => value(cx.length()),
        sci::ADD_TEXT => {
            insert_at_caret(cx, &lossy(&request.text));
            done()
        }
        sci::ADD_STYLED_TEXT => {
            let bytes: Vec<u8> = request.text.iter().step_by(2).copied().collect();
            insert_at_caret(cx, &lossy(&bytes));
            done()
        }
        sci::APPEND_TEXT => {
            let end = cx.length();
            keep_selection(cx, |cx| cx.edit(end..end, &lossy(&request.text)));
            done()
        }
        sci::INSERT_TEXT => {
            let caret = cx.main_selection().1;
            let position = if w < 0 { caret } else { cx.position(w) };
            cx.edit(position..position, &lossy(&request.text));
            if w < 0 {
                cx.select(caret, caret);
            }
            done()
        }
        sci::DELETE_RANGE => {
            let start = cx.position(w);
            let end = cx.position(w.saturating_add(l.max(0)));
            if start < end {
                cx.edit(start..end, "");
            }
            done()
        }
        sci::CLEAR_ALL => {
            let end = cx.length();
            cx.edit(0..end, "");
            done()
        }
        sci::REPLACE_SEL => {
            let text = lossy(&request.text);
            cx.grouped(|cx| {
                if cx.selections().0.len() > 1 {
                    cx.replace_selections(|_| String::new());
                    let caret = cx.main_selection().1;
                    cx.select(caret, caret);
                }
                cx.replace_selections(|_| text.to_string());
            });
            cx.port.scroll_to_caret(view);
            done()
        }
        sci::REPLACE_RECTANGULAR => {
            replace_rectangular(cx, &lossy(&request.text));
            done()
        }
        sci::UNDO => {
            cx.port.undo(view);
            cx.state.revision += 1;
            done()
        }
        sci::REDO => {
            cx.port.redo(view);
            cx.state.revision += 1;
            done()
        }
        sci::CAN_UNDO => flag(cx.port.can_undo(view)),
        sci::CAN_REDO => flag(cx.port.can_redo(view)),
        sci::BEGIN_UNDO_ACTION => {
            cx.port.begin_undo(view);
            done()
        }
        sci::END_UNDO_ACTION => {
            cx.port.end_undo(view);
            done()
        }
        sci::EMPTY_UNDO_BUFFER => {
            cx.port.clear_undo_history(view);
            done()
        }
        sci::GET_READ_ONLY => flag(cx.port.read_only(view)),
        sci::SET_READ_ONLY => {
            cx.port.set_read_only(view, w != 0);
            done()
        }
        sci::GET_MODIFY => flag(cx.port.modified(view)),
        sci::SET_SAVE_POINT => {
            cx.port.set_save_point(view);
            done()
        }
        sci::GET_EOL_MODE => value(cx.port.eol(view).code()),
        sci::SET_EOL_MODE => {
            if let Some(eol) = Eol::from_code(w) {
                cx.port.set_eol(view, eol);
            }
            done()
        }
        sci::CONVERT_EOLS => {
            if let Some(eol) = Eol::from_code(w) {
                convert_eols(cx, eol);
            }
            done()
        }
        sci::GET_TAB_WIDTH => value(cx.tab_width()),
        sci::SET_TAB_WIDTH => {
            cx.port.set_tab_width(view, w.clamp(1, 256) as usize);
            done()
        }
        sci::GET_USE_TABS => flag(cx.port.use_tabs(view)),
        sci::SET_USE_TABS => {
            cx.port.set_use_tabs(view, w != 0);
            done()
        }
        sci::LINE_FROM_POSITION => {
            if w <= 0 {
                return value(0);
            }
            value(cx.line_of(cx.position(w)))
        }
        sci::POSITION_FROM_LINE => {
            if w < 0 {
                let (anchor, caret) = cx.main_selection();
                return value(cx.line_start(cx.line_of(anchor.min(caret))));
            }
            if w as u64 > cx.line_count() as u64 {
                return value(-1);
            }
            value(cx.line_start(w as usize))
        }
        sci::GET_LINE_END_POSITION => value(
            cx.valid_line(w)
                .map_or(if w < 0 { 0 } else { cx.length() }, |line| {
                    cx.line_end(line)
                }),
        ),
        sci::LINE_LENGTH => value(
            cx.valid_line(w)
                .map_or(0, |line| cx.line_start(line + 1) - cx.line_start(line)),
        ),
        sci::GET_COLUMN => value(cx.column(cx.position(w))),
        sci::FIND_COLUMN => {
            value(cx.position_at_column(cx.line(w), usize::try_from(l).unwrap_or(0)))
        }
        sci::GET_LINE_INDENTATION => value(cx.column(indent_end(cx, cx.line(w)))),
        sci::GET_LINE_INDENT_POSITION => value(indent_end(cx, cx.line(w))),
        sci::SET_LINE_INDENTATION => {
            set_indentation(cx, cx.line(w), l.clamp(0, 10_000) as usize);
            done()
        }
        sci::POSITION_BEFORE => value(cx.step(cx.position(w), false)),
        sci::POSITION_AFTER => value(cx.step(cx.position(w), true)),
        sci::POSITION_RELATIVE => value(relative(cx, w, l, |_| 1)),
        sci::POSITION_RELATIVE_CODE_UNITS => value(relative(cx, w, l, char::len_utf16)),
        sci::COUNT_CHARACTERS => value(cx.text(cx.position(w)..cx.position(l)).chars().count()),
        sci::COUNT_CODE_UNITS => value(
            cx.text(cx.position(w)..cx.position(l))
                .encode_utf16()
                .count(),
        ),
        sci::WORD_START_POSITION => value(cx.word_start(cx.position(w), l != 0)),
        sci::WORD_END_POSITION => value(cx.word_end(cx.position(w), l != 0)),
        sci::IS_RANGE_WORD => {
            let (start, end) = (cx.position(w), cx.position(l));
            flag(
                start < end && cx.word_end(start, true) == end && cx.word_start(end, true) == start,
            )
        }
        sci::ENCODED_FROM_UTF8 => text_reply(request, request.text.clone()),
        _ => None,
    }
}

fn insert_at_caret(cx: &mut Context<'_>, text: &str) {
    let caret = cx.main_selection().1;
    if cx.edit(caret..caret, text) {
        cx.select(caret + text.len(), caret + text.len());
    }
}

fn keep_selection<T>(cx: &mut Context<'_>, action: impl FnOnce(&mut Context<'_>) -> T) -> T {
    let (selections, main) = cx.selections();
    let result = action(cx);
    cx.select_all(selections, main);
    result
}

fn indent_end(cx: &Context<'_>, line: usize) -> usize {
    let end = cx.line_end(line);
    cx.skip_forward(cx.line_start(line), |c| matches!(c, ' ' | '\t'))
        .min(end)
}

fn set_indentation(cx: &mut Context<'_>, line: usize, width: usize) {
    let tab = cx.tab_width();
    let text = if cx.port.use_tabs(cx.view) {
        "\t".repeat(width / tab) + &" ".repeat(width % tab)
    } else {
        " ".repeat(width)
    };
    let range = cx.line_start(line)..indent_end(cx, line);
    if cx.text(range.clone()) != text {
        cx.edit(range, &text);
    }
}

fn relative(cx: &Context<'_>, from: i64, distance: i64, width: impl Fn(char) -> usize) -> usize {
    let start = cx.position(from);
    let mut left = distance.unsigned_abs() as usize;
    let accept = |character: char, left: &mut usize| {
        let step = width(character);
        if *left < step {
            return false;
        }
        *left -= step;
        true
    };
    let cell = std::cell::RefCell::new(&mut left);
    if distance < 0 {
        cx.skip_backward(start, |c| accept(c, &mut cell.borrow_mut()))
    } else {
        cx.skip_forward(start, |c| accept(c, &mut cell.borrow_mut()))
    }
}

fn convert_eols(cx: &mut Context<'_>, eol: Eol) {
    let text = cx.text(0..cx.length());
    let bytes = text.as_bytes();
    let mut breaks = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let width = match (bytes[index], bytes.get(index + 1)) {
            (b'\r', Some(b'\n')) => 2,
            (b'\r' | b'\n', _) => 1,
            _ => 0,
        };
        if width > 0 && text[index..index + width] != *eol.as_str() {
            breaks.push((index, width));
        }
        index += width.max(1);
    }
    drop(text);
    cx.grouped(|cx| {
        for (start, width) in breaks.into_iter().rev() {
            cx.edit(start..start + width, eol.as_str());
        }
    });
}

fn replace_rectangular(cx: &mut Context<'_>, text: &str) {
    let (anchor, caret) = cx.main_selection();
    let start = anchor.min(caret);
    let first = cx.line_of(start);
    let column = cx.column(start);
    let eol = cx.port.eol(cx.view).as_str();
    cx.grouped(|cx| {
        cx.edit(start..anchor.max(caret), "");
        for (offset, row) in text.lines().enumerate() {
            let line = first + offset;
            if line >= cx.line_count() {
                let end = cx.length();
                cx.edit(end..end, eol);
            }
            let position = cx.position_at_column(line, column);
            let padding = " ".repeat(column.saturating_sub(cx.column(position)));
            cx.edit(position..position, &(padding + row));
        }
    });
    cx.select(start, start);
}
