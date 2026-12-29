use super::context::{Context, ordered};
use super::{done, flag, text_reply, value};
use crate::protocol::{Reply, Request};
use crate::sci;

pub fn handle(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    let (w, l) = (request.wparam, request.lparam);
    match request.message {
        sci::GET_CURRENT_POS => value(cx.main_selection().1),
        sci::GET_ANCHOR => value(cx.main_selection().0),
        sci::GET_SELECTION_START => value(main_range(cx).0),
        sci::GET_SELECTION_END => value(main_range(cx).1),
        sci::SET_CURRENT_POS => {
            let anchor = cx.main_selection().0;
            cx.select(anchor, cx.position(w));
            done()
        }
        sci::SET_ANCHOR => {
            let caret = cx.main_selection().1;
            cx.select(cx.position(w), caret);
            done()
        }
        sci::SET_SELECTION_START => {
            let start = cx.position(w);
            let caret = cx.main_selection().1.max(start);
            cx.select(start, caret);
            done()
        }
        sci::SET_SELECTION_END => {
            let end = cx.position(w);
            let anchor = cx.main_selection().0.min(end);
            cx.select(anchor, end);
            done()
        }
        sci::SET_EMPTY_SELECTION => {
            let position = cx.position(w);
            cx.select(position, position);
            done()
        }
        sci::SET_SEL => {
            let caret = cx.position_or_end(l);
            let anchor = if w < 0 { caret } else { cx.position(w) };
            cx.select(anchor, caret);
            cx.port.scroll_to_caret(cx.view);
            done()
        }
        sci::SELECT_ALL => {
            cx.select(0, cx.length());
            done()
        }
        sci::GOTO_POS => {
            cx.go_to(cx.position(w));
            done()
        }
        sci::GOTO_LINE => {
            let position = match usize::try_from(w) {
                Ok(line) if line >= cx.line_count() => cx.length(),
                _ => cx.line_start(cx.line(w)),
            };
            cx.go_to(position);
            done()
        }
        sci::GET_SEL_TEXT => text_reply(request, selected_text(cx)),
        sci::GET_SELECTIONS => value(cx.selections().0.len()),
        sci::GET_SELECTION_EMPTY => flag(
            cx.selections()
                .0
                .iter()
                .all(|(anchor, caret)| anchor == caret),
        ),
        sci::GET_MAIN_SELECTION => value(cx.selections().1),
        sci::SET_MAIN_SELECTION => {
            let (selections, main) = cx.selections();
            let main = usize::try_from(w)
                .ok()
                .filter(|&index| index < selections.len())
                .unwrap_or(main);
            cx.select_all(selections, main);
            done()
        }
        sci::SET_SELECTION => {
            cx.select(cx.position(l), cx.position(w));
            done()
        }
        sci::ADD_SELECTION => {
            let (mut selections, _) = cx.selections();
            let added = (cx.position(l), cx.position(w));
            selections.retain(|existing| *existing != added);
            selections.push(added);
            let main = selections.len() - 1;
            cx.select_all(selections, main);
            done()
        }
        sci::CLEAR_SELECTIONS => {
            cx.select(0, 0);
            done()
        }
        sci::DROP_SELECTION_N => {
            let (mut selections, main) = cx.selections();
            if let Ok(index) = usize::try_from(w)
                && index < selections.len()
                && selections.len() > 1
            {
                selections.remove(index);
                let main = if main >= index && main > 0 {
                    main - 1
                } else {
                    main
                };
                cx.select_all(selections, main);
            }
            done()
        }
        sci::ROTATE_SELECTION => {
            let (selections, main) = cx.selections();
            let next = (main + 1) % selections.len();
            cx.select_all(selections, next);
            done()
        }
        sci::SWAP_MAIN_ANCHOR_CARET => {
            let (mut selections, main) = cx.selections();
            let (anchor, caret) = selections[main];
            selections[main] = (caret, anchor);
            cx.select_all(selections, main);
            done()
        }
        sci::GET_SELECTION_N_CARET => value(nth(cx, w).1),
        sci::GET_SELECTION_N_ANCHOR => value(nth(cx, w).0),
        sci::GET_SELECTION_N_START => {
            let (anchor, caret) = nth(cx, w);
            value(anchor.min(caret))
        }
        sci::GET_SELECTION_N_END => {
            let (anchor, caret) = nth(cx, w);
            value(anchor.max(caret))
        }
        sci::SET_SELECTION_N_CARET => update_nth(cx, w, l, |(anchor, _), to| (anchor, to)),
        sci::SET_SELECTION_N_ANCHOR => update_nth(cx, w, l, |(_, caret), to| (to, caret)),
        sci::SET_SELECTION_N_START => update_nth(cx, w, l, |(_, caret), to| (to, caret.max(to))),
        sci::SET_SELECTION_N_END => update_nth(cx, w, l, |(anchor, _), to| (anchor.min(to), to)),
        sci::GET_SELECTION_N_CARET_VIRTUAL_SPACE
        | sci::GET_SELECTION_N_ANCHOR_VIRTUAL_SPACE
        | sci::GET_SELECTION_N_START_VIRTUAL_SPACE
        | sci::GET_SELECTION_N_END_VIRTUAL_SPACE
        | sci::GET_RECTANGULAR_SELECTION_CARET_VIRTUAL_SPACE
        | sci::GET_RECTANGULAR_SELECTION_ANCHOR_VIRTUAL_SPACE
        | sci::SET_SELECTION_N_CARET_VIRTUAL_SPACE
        | sci::SET_SELECTION_N_ANCHOR_VIRTUAL_SPACE
        | sci::SET_RECTANGULAR_SELECTION_CARET_VIRTUAL_SPACE
        | sci::SET_RECTANGULAR_SELECTION_ANCHOR_VIRTUAL_SPACE => done(),
        sci::SELECTION_IS_RECTANGLE => flag(cx.port.rectangular_selection(cx.view)),
        sci::GET_RECTANGULAR_SELECTION_CARET => value(rectangle(cx).1),
        sci::GET_RECTANGULAR_SELECTION_ANCHOR => value(rectangle(cx).0),
        sci::SET_RECTANGULAR_SELECTION_CARET => {
            let anchor = rectangle(cx).0;
            select_rectangle(cx, anchor, cx.position(w));
            done()
        }
        sci::SET_RECTANGULAR_SELECTION_ANCHOR => {
            let caret = rectangle(cx).1;
            select_rectangle(cx, cx.position(w), caret);
            done()
        }
        sci::GET_LINE_SEL_START_POSITION => value(line_selection(cx, w).map_or(-1, |r| r.0 as i64)),
        sci::GET_LINE_SEL_END_POSITION => value(line_selection(cx, w).map_or(-1, |r| r.1 as i64)),
        _ => None,
    }
}

pub fn selected_text(cx: &Context<'_>) -> String {
    let (mut selections, _) = cx.selections();
    selections.sort_unstable_by_key(|&(anchor, caret)| anchor.min(caret));
    let parts: Vec<String> = selections
        .iter()
        .map(|&(anchor, caret)| cx.text(ordered(anchor, caret)))
        .collect();
    if cx.port.rectangular_selection(cx.view) {
        let eol = cx.port.eol(cx.view).as_str();
        return parts.into_iter().map(|part| part + eol).collect();
    }
    let separator = cx.state.texts.get(&(sci::GET_COPY_SEPARATOR, 0));
    parts.join(separator.map_or("", String::as_str))
}

fn main_range(cx: &Context<'_>) -> (usize, usize) {
    let (anchor, caret) = cx.main_selection();
    (anchor.min(caret), anchor.max(caret))
}

fn nth(cx: &Context<'_>, index: i64) -> (usize, usize) {
    let (selections, _) = cx.selections();
    usize::try_from(index)
        .ok()
        .and_then(|index| selections.get(index).copied())
        .unwrap_or_default()
}

fn update_nth(
    cx: &mut Context<'_>,
    index: i64,
    position: i64,
    change: impl Fn((usize, usize), usize) -> (usize, usize),
) -> Option<Reply> {
    let (mut selections, main) = cx.selections();
    let position = cx.position(position);
    if let Some(selection) = usize::try_from(index)
        .ok()
        .and_then(|index| selections.get_mut(index))
    {
        *selection = change(*selection, position);
        cx.select_all(selections, main);
    }
    done()
}

fn rectangle(cx: &Context<'_>) -> (usize, usize) {
    if cx.port.rectangular_selection(cx.view) || cx.selections().0.len() > 1 {
        let (anchor, caret) = cx.state.rectangle;
        (cx.position(anchor as i64), cx.position(caret as i64))
    } else {
        cx.main_selection()
    }
}

fn select_rectangle(cx: &mut Context<'_>, anchor: usize, caret: usize) {
    cx.state.rectangle = (anchor, caret);
    let (from, to) = (cx.line_of(anchor), cx.line_of(caret));
    let (left, right) = (cx.column(anchor), cx.column(caret));
    let selections: Vec<_> = (from.min(to)..=from.max(to))
        .map(|line| {
            (
                cx.position_at_column(line, left),
                cx.position_at_column(line, right),
            )
        })
        .collect();
    let main = if to < from { 0 } else { selections.len() - 1 };
    cx.select_all(selections, main);
}

fn line_selection(cx: &Context<'_>, line: i64) -> Option<(usize, usize)> {
    let line = cx.valid_line(line)?;
    let (start, end) = (cx.line_start(line), cx.line_end(line));
    cx.selections().0.into_iter().find_map(|(anchor, caret)| {
        let range = ordered(anchor, caret);
        (range.start <= end && range.end >= start)
            .then(|| (range.start.max(start), range.end.min(end)))
    })
}
