use super::context::{Context, lossy};
use super::{MAX_STORED_VALUES, done, flag, text_reply, value};
use crate::port::CompletionList;
use crate::protocol::{Reply, Request};
use crate::sci;

const BRACES: &[(char, char)] = &[('(', ')'), ('[', ']'), ('{', '}'), ('<', '>')];
const SCAN_CHUNK: usize = 1 << 14;

pub fn handle(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    scrolling(cx, request)
        .or_else(|| markers(cx, request))
        .or_else(|| indicators(cx, request))
        .or_else(|| folding(cx, request))
        .or_else(|| popups(cx, request))
        .or_else(|| styling(cx, request))
}

fn scrolling(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    let (w, l) = (request.wparam, request.lparam);
    let view = cx.view;
    match request.message {
        sci::GET_FIRST_VISIBLE_LINE => value(cx.port.first_visible_line(view)),
        sci::SET_FIRST_VISIBLE_LINE => {
            cx.port
                .set_first_visible_line(view, usize::try_from(w).unwrap_or(0));
            done()
        }
        sci::LINES_ON_SCREEN => value(cx.port.lines_on_screen(view)),
        sci::LINE_SCROLL => {
            let first = cx.port.first_visible_line(view) as i64;
            let line = first.saturating_add(l).max(0) as usize;
            cx.port.set_first_visible_line(view, line);
            if w != 0 {
                cx.port.scroll_columns(view, w);
            }
            value(1)
        }
        sci::LINE_SCROLL_DOWN | sci::LINE_SCROLL_UP => {
            let first = cx.port.first_visible_line(view);
            let line = if request.message == sci::LINE_SCROLL_DOWN {
                first + 1
            } else {
                first.saturating_sub(1)
            };
            cx.port.set_first_visible_line(view, line);
            done()
        }
        sci::SCROLL_CARET | sci::SCROLL_RANGE | sci::CHOOSE_CARET_X => {
            cx.port.scroll_to_caret(view);
            done()
        }
        sci::VERTICAL_CENTRE_CARET => {
            let line = cx.line_of(cx.main_selection().1);
            let half = cx.port.lines_on_screen(view) / 2;
            let first = cx.port.visible_from_line(view, line).saturating_sub(half);
            cx.port.set_first_visible_line(view, first);
            done()
        }
        sci::SCROLL_TO_START => {
            cx.port.set_first_visible_line(view, 0);
            done()
        }
        sci::SCROLL_TO_END => {
            let last = cx.port.visible_from_line(view, cx.line_count());
            let first = last.saturating_sub(cx.port.lines_on_screen(view));
            cx.port.set_first_visible_line(view, first);
            done()
        }
        sci::MOVE_CARET_INSIDE_VIEW => {
            let caret = cx.main_selection().1;
            let first = cx.port.first_visible_line(view);
            let last = first + cx.port.lines_on_screen(view).saturating_sub(1);
            let visible = cx.port.visible_from_line(view, cx.line_of(caret));
            if !(first..=last).contains(&visible) {
                let line = cx.port.line_from_visible(view, visible.clamp(first, last));
                let line = cx.line(line as i64);
                let position = cx.position_at_column(line, cx.column(caret));
                cx.select(position, position);
            }
            done()
        }
        sci::POINT_X_FROM_POSITION => value(cx.port.point_from_position(view, cx.position(l)).0),
        sci::POINT_Y_FROM_POSITION => value(cx.port.point_from_position(view, cx.position(l)).1),
        sci::POSITION_FROM_POINT | sci::CHAR_POSITION_FROM_POINT => {
            let found = cx.port.position_from_point(view, w as i32, l as i32);
            value(found.unwrap_or_else(|| cx.length()))
        }
        sci::POSITION_FROM_POINT_CLOSE | sci::CHAR_POSITION_FROM_POINT_CLOSE => {
            let found = cx.port.position_from_point(view, w as i32, l as i32);
            value(found.map_or(-1, |position| position as i64))
        }
        sci::TEXT_HEIGHT => value(cx.port.line_height(view)),
        sci::TEXT_WIDTH => {
            let characters = lossy(&request.text).chars().count() as i64;
            value(characters * i64::from(cx.port.char_width(view)))
        }
        sci::GET_ZOOM => value(cx.port.zoom(view)),
        sci::SET_ZOOM => zoom_to(cx, w),
        sci::ZOOM_IN => zoom_to(cx, i64::from(cx.port.zoom(view)) + 1),
        sci::ZOOM_OUT => zoom_to(cx, i64::from(cx.port.zoom(view)) - 1),
        sci::GET_WRAP_MODE => flag(cx.port.wrap(view)),
        sci::SET_WRAP_MODE => {
            cx.port.set_wrap(view, w != 0);
            done()
        }
        sci::GET_VIEW_WS => flag(cx.port.show_whitespace(view)),
        sci::SET_VIEW_WS => {
            cx.port.set_show_whitespace(view, w != 0);
            done()
        }
        sci::GET_VIEW_EOL => flag(cx.port.show_eol(view)),
        sci::SET_VIEW_EOL => {
            cx.port.set_show_eol(view, w != 0);
            done()
        }
        sci::GET_OVERTYPE => flag(cx.port.overtype(view)),
        sci::SET_OVERTYPE => {
            cx.port.set_overtype(view, w != 0);
            done()
        }
        sci::GET_FOCUS => flag(cx.port.focused(view)),
        sci::SET_FOCUS if w == 0 => done(),
        sci::GRAB_FOCUS | sci::SET_FOCUS => {
            cx.port.focus(view);
            done()
        }
        _ => None,
    }
}

fn zoom_to(cx: &mut Context<'_>, zoom: i64) -> Option<Reply> {
    cx.port.set_zoom(cx.view, zoom.clamp(-10, 60) as i32);
    done()
}

fn markers(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    let (w, l) = (request.wparam, request.lparam);
    let view = cx.view;
    let bit = |number: i64| (0..32).contains(&number).then(|| 1u32 << number);
    match request.message {
        sci::MARKER_ADD => {
            let (Some(line), Some(mask)) = (cx.valid_line(w), bit(l)) else {
                return value(-1);
            };
            cx.port
                .set_markers(view, line, cx.port.markers(view, line) | mask);
            let handles = &mut cx.state.marker_handles;
            if handles.len() >= MAX_STORED_VALUES {
                handles.clear();
            }
            handles.push((line, mask));
            value(handles.len())
        }
        sci::MARKER_ADD_SET => {
            if let Some(line) = cx.valid_line(w) {
                cx.port
                    .set_markers(view, line, cx.port.markers(view, line) | l as u32);
            }
            done()
        }
        sci::MARKER_DELETE => {
            if let Some(line) = cx.valid_line(w) {
                let removed = if l == -1 {
                    u32::MAX
                } else {
                    bit(l).unwrap_or(0)
                };
                cx.port
                    .set_markers(view, line, cx.port.markers(view, line) & !removed);
            }
            done()
        }
        sci::MARKER_DELETE_ALL => {
            let mask = if w == -1 {
                u32::MAX
            } else {
                bit(w).unwrap_or(0)
            };
            let lines = cx.line_count();
            let mut from = 0;
            while let Some(line) = cx.port.next_marker(view, from, lines, mask) {
                cx.port
                    .set_markers(view, line, cx.port.markers(view, line) & !mask);
                from = line + 1;
            }
            done()
        }
        sci::MARKER_GET => value(
            cx.valid_line(w)
                .map_or(0, |line| cx.port.markers(view, line) as i32),
        ),
        sci::MARKER_NEXT => {
            let from = usize::try_from(w).unwrap_or(0);
            let lines = cx.line_count();
            value(
                cx.port
                    .next_marker(view, from, lines, l as u32)
                    .map_or(-1, |line| line as i64),
            )
        }
        sci::MARKER_PREVIOUS => {
            if w < 0 {
                return value(-1);
            }
            let from = cx.line(w);
            value(
                cx.port
                    .previous_marker(view, from, l as u32)
                    .map_or(-1, |line| line as i64),
            )
        }
        sci::MARKER_LINE_FROM_HANDLE => value(marker_of(cx, w).map_or(-1, |(line, _)| line as i64)),
        sci::MARKER_DELETE_HANDLE => {
            if let Some((line, mask)) = marker_of(cx, w) {
                cx.port
                    .set_markers(view, line, cx.port.markers(view, line) & !mask);
            }
            done()
        }
        _ => None,
    }
}

fn marker_of(cx: &Context<'_>, handle: i64) -> Option<(usize, u32)> {
    let index = usize::try_from(handle).ok()?.checked_sub(1)?;
    let &(line, mask) = cx.state.marker_handles.get(index)?;
    (line < cx.line_count() && cx.port.markers(cx.view, line) & mask != 0).then_some((line, mask))
}

fn indicators(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    let (w, l) = (request.wparam, request.lparam);
    let view = cx.view;
    match request.message {
        sci::SET_INDICATOR_CURRENT => {
            cx.state.indicator = w.clamp(0, 43) as u32;
            done()
        }
        sci::GET_INDICATOR_CURRENT => value(cx.state.indicator),
        sci::SET_INDICATOR_VALUE => {
            cx.state.indicator_value = w as i32;
            done()
        }
        sci::GET_INDICATOR_VALUE => value(cx.state.indicator_value),
        sci::INDICATOR_FILL_RANGE | sci::INDICATOR_CLEAR_RANGE => {
            let start = cx.position(w);
            let end = cx.position(w.saturating_add(l.max(0)));
            if start < end {
                let id = cx.state.indicator;
                if request.message == sci::INDICATOR_FILL_RANGE {
                    let value = cx.state.indicator_value.max(1);
                    cx.port.fill_indicator(view, id, start..end, value);
                } else {
                    cx.port.clear_indicator(view, id, start..end);
                }
            }
            done()
        }
        sci::INDICATOR_ALL_ON_FOR => {
            let position = cx.position(w);
            let mask = (0..32u32)
                .filter(|&id| {
                    cx.port
                        .indicator_run(view, id, position)
                        .is_some_and(|run| run.value != 0)
                })
                .fold(0u32, |mask, id| mask | 1 << id);
            value(mask as i32)
        }
        sci::INDICATOR_VALUE_AT => value(indicator(cx, w, l).map_or(0, |run| run.value)),
        sci::INDICATOR_START => value(indicator(cx, w, l).map_or(0, |run| run.range.start)),
        sci::INDICATOR_END => {
            value(indicator(cx, w, l).map_or_else(|| cx.length(), |run| run.range.end))
        }
        _ => None,
    }
}

fn indicator(cx: &Context<'_>, id: i64, position: i64) -> Option<crate::port::IndicatorRun> {
    let id = u32::try_from(id).ok()?;
    cx.port.indicator_run(cx.view, id, cx.position(position))
}

fn folding(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    let (w, l) = (request.wparam, request.lparam);
    let view = cx.view;
    match request.message {
        sci::GET_FOLD_LEVEL => value(level(cx, cx.line(w))),
        sci::SET_FOLD_LEVEL => value(level(cx, cx.line(w))),
        sci::GET_FOLD_EXPANDED => flag(cx.port.fold_expanded(view, cx.line(w))),
        sci::SET_FOLD_EXPANDED
        | sci::FOLD_LINE
        | sci::FOLD_CHILDREN
        | sci::TOGGLE_FOLD
        | sci::TOGGLE_FOLD_SHOW_TEXT => {
            let line = cx.line(w);
            let expanded = cx.port.fold_expanded(view, line);
            let wanted = match (request.message, l) {
                (sci::SET_FOLD_EXPANDED, state) => state != 0,
                (sci::FOLD_LINE | sci::FOLD_CHILDREN, 0) => false,
                (sci::FOLD_LINE | sci::FOLD_CHILDREN, 1) => true,
                _ => !expanded,
            };
            cx.port.set_fold_expanded(view, line, wanted);
            if request.message == sci::FOLD_CHILDREN {
                let last = last_child(cx, line, None);
                for child in line + 1..=last {
                    if level(cx, child) & sci::FOLD_HEADER != 0 {
                        cx.port.set_fold_expanded(view, child, wanted);
                    }
                }
            }
            done()
        }
        sci::EXPAND_CHILDREN => {
            let line = cx.line(w);
            for child in line..=last_child(cx, line, None) {
                if level(cx, child) & sci::FOLD_HEADER != 0 {
                    cx.port.set_fold_expanded(view, child, true);
                }
            }
            done()
        }
        sci::FOLD_ALL => {
            let headers: Vec<usize> = (0..cx.line_count())
                .filter(|&line| level(cx, line) & sci::FOLD_HEADER != 0)
                .collect();
            let wanted = match w & 3 {
                0 => false,
                1 => true,
                _ => !headers
                    .first()
                    .is_none_or(|&line| cx.port.fold_expanded(view, line)),
            };
            for line in headers {
                cx.port.set_fold_expanded(view, line, wanted);
            }
            done()
        }
        sci::CONTRACTED_FOLD_NEXT => value(
            (cx.line(w)..cx.line_count())
                .find(|&line| {
                    level(cx, line) & sci::FOLD_HEADER != 0 && !cx.port.fold_expanded(view, line)
                })
                .map_or(-1, |line| line as i64),
        ),
        sci::GET_FOLD_PARENT => {
            let line = cx.line(w);
            let own = level(cx, line) & sci::FOLD_NUMBER_MASK;
            value(
                (0..line)
                    .rev()
                    .find(|&above| {
                        let level = level(cx, above);
                        level & sci::FOLD_HEADER != 0 && level & sci::FOLD_NUMBER_MASK < own
                    })
                    .map_or(-1, |line| line as i64),
            )
        }
        sci::GET_LAST_CHILD => value(last_child(cx, cx.line(w), (l >= 0).then_some(l))),
        sci::GET_LINE_VISIBLE => flag(cx.port.line_visible(view, cx.line(w))),
        sci::GET_ALL_LINES_VISIBLE => {
            flag((0..cx.line_count()).all(|line| cx.port.line_visible(view, line)))
        }
        sci::SHOW_LINES | sci::HIDE_LINES => {
            let lines = cx.line(w)..cx.line(l) + 1;
            if !lines.is_empty() {
                let visible = request.message == sci::SHOW_LINES;
                cx.port.set_lines_visible(view, lines, visible);
            }
            done()
        }
        sci::ENSURE_VISIBLE | sci::ENSURE_VISIBLE_ENFORCE_POLICY => {
            cx.port.reveal_line(view, cx.line(w));
            done()
        }
        sci::VISIBLE_FROM_DOC_LINE => value(cx.port.visible_from_line(view, cx.line(w))),
        sci::DOC_LINE_FROM_VISIBLE => {
            let visible = usize::try_from(w).unwrap_or(0);
            value(cx.line(cx.port.line_from_visible(view, visible) as i64))
        }
        sci::WRAP_COUNT => {
            let line = cx.line(w);
            let first = cx.port.visible_from_line(view, line);
            let next = cx.port.visible_from_line(view, line + 1);
            value(next.saturating_sub(first).max(1))
        }
        _ => None,
    }
}

fn level(cx: &Context<'_>, line: usize) -> i64 {
    cx.port.fold_level(cx.view, line)
}

fn last_child(cx: &Context<'_>, line: usize, limit: Option<i64>) -> usize {
    let own = limit.unwrap_or_else(|| level(cx, line)) & sci::FOLD_NUMBER_MASK;
    (line + 1..cx.line_count())
        .take_while(|&child| {
            let level = level(cx, child);
            level & sci::FOLD_WHITE != 0 || level & sci::FOLD_NUMBER_MASK > own
        })
        .last()
        .unwrap_or(line)
}

fn popups(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    let (w, l) = (request.wparam, request.lparam);
    let view = cx.view;
    match request.message {
        sci::AUTO_C_SHOW | sci::USER_LIST_SHOW => {
            let is_user_list = request.message == sci::USER_LIST_SHOW;
            let number = |cx: &Context<'_>, key| {
                super::properties::number(cx, key, 0).and_then(|code| char::from_u32(code as u32))
            };
            let separator = number(cx, sci::AUTO_C_GET_SEPARATOR).unwrap_or(' ');
            let kind = number(cx, sci::AUTO_C_GET_TYPE_SEPARATOR).unwrap_or('?');
            let items = lossy(&request.text)
                .split(separator)
                .map(|item| item.split(kind).next().unwrap_or(item).to_owned())
                .filter(|item| !item.is_empty())
                .collect();
            let typed = if is_user_list {
                0
            } else {
                usize::try_from(w).unwrap_or(0)
            };
            cx.state.completion_start = cx.main_selection().1.saturating_sub(typed);
            let list = CompletionList {
                typed,
                items,
                user_list: is_user_list.then_some(w as i32),
            };
            cx.port.show_completion(view, list);
            done()
        }
        sci::AUTO_C_CANCEL => {
            cx.port.cancel_completion(view);
            done()
        }
        sci::AUTO_C_COMPLETE => {
            cx.port.accept_completion(view);
            cx.state.revision += 1;
            done()
        }
        sci::AUTO_C_ACTIVE => flag(cx.port.completion(view).is_some()),
        sci::AUTO_C_POS_START => value(cx.state.completion_start),
        sci::AUTO_C_GET_CURRENT_TEXT => {
            text_reply(request, cx.port.completion(view).unwrap_or_default())
        }
        sci::CALL_TIP_SHOW => {
            let position = cx.position(w);
            cx.state.call_tip_position = position;
            cx.port.show_call_tip(view, position, &lossy(&request.text));
            done()
        }
        sci::CALL_TIP_CANCEL => {
            cx.port.cancel_call_tip(view);
            done()
        }
        sci::CALL_TIP_ACTIVE => flag(cx.port.call_tip_active(view)),
        sci::CALL_TIP_POS_START => value(cx.state.call_tip_position),
        sci::CALL_TIP_SET_POS_START => {
            cx.state.call_tip_position = cx.position(w);
            done()
        }
        sci::CALL_TIP_SET_HLT => {
            let start = usize::try_from(w).unwrap_or(0);
            let end = usize::try_from(l).unwrap_or(0).max(start);
            cx.port.highlight_call_tip(view, start..end);
            done()
        }
        sci::BRACE_HIGHLIGHT => {
            let braces = (w >= 0).then(|| (cx.position(w), (l >= 0).then(|| cx.position(l))));
            cx.port.highlight_braces(view, braces);
            done()
        }
        sci::BRACE_BAD_LIGHT => {
            let braces = (w >= 0).then(|| (cx.position(w), None));
            cx.port.highlight_braces(view, braces);
            done()
        }
        sci::BRACE_MATCH => value(brace_match(cx, w).map_or(-1, |position| position as i64)),
        _ => None,
    }
}

fn brace_match(cx: &Context<'_>, position: i64) -> Option<usize> {
    let origin = usize::try_from(position)
        .ok()
        .filter(|&position| position < cx.length())
        .map(|_| cx.position(position))?;
    let brace = cx.character(origin)?;
    let &(open, close) = BRACES
        .iter()
        .find(|&&(open, close)| brace == open || brace == close)?;
    let forward = brace == open;
    let style = cx.port.style_at(cx.view, origin);
    let mut depth = 0usize;
    let mut edge = if forward { origin } else { cx.next(origin) };
    loop {
        let (from, to) = if forward {
            (edge, cx.position((edge + SCAN_CHUNK) as i64))
        } else {
            (cx.position(edge.saturating_sub(SCAN_CHUNK) as i64), edge)
        };
        if from == to {
            return None;
        }
        let text = cx.text(from..to);
        let mut visit = |offset: usize, character: char| {
            if (character != open && character != close)
                || cx.port.style_at(cx.view, from + offset) != style
            {
                return false;
            }
            if character == brace {
                depth += 1;
            } else {
                depth -= 1;
            }
            depth == 0
        };
        let found = if forward {
            text.char_indices().find(|&(o, c)| visit(o, c))
        } else {
            text.char_indices().rev().find(|&(o, c)| visit(o, c))
        };
        if let Some((offset, _)) = found {
            return Some(from + offset);
        }
        edge = if forward { to } else { from };
    }
}

fn styling(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    let (w, l) = (request.wparam, request.lparam);
    let view = cx.view;
    match request.message {
        sci::GET_STYLE_AT | sci::GET_STYLE_INDEX_AT => {
            let inside = usize::try_from(w).is_ok_and(|position| position < cx.length());
            value(if inside {
                cx.port.style_at(view, cx.position(w))
            } else {
                0
            })
        }
        sci::GET_END_STYLED => value(cx.length()),
        sci::START_STYLING => {
            cx.state.styling_position = cx.position(w);
            done()
        }
        sci::SET_STYLING | sci::SET_STYLING_EX => {
            let start = cx.position(cx.state.styling_position as i64);
            let end = cx.position((start as i64).saturating_add(w.max(0)));
            if request.message == sci::SET_STYLING {
                cx.port.set_styles(view, start, &vec![l as u8; end - start]);
            } else {
                let count = request.text.len().min(end - start);
                cx.port.set_styles(view, start, &request.text[..count]);
            }
            cx.state.styling_position = end;
            done()
        }
        _ => None,
    }
}
