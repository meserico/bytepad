use super::context::{Context, lossy};
use super::{MAX_STORED_VALUES, done, text_reply, value};
use crate::port::Appearance;
use crate::protocol::{Reply, Request};
use crate::sci;

const GLOBAL_VALUES: &[(u32, u32, i64)] = &[
    (sci::SET_UNDO_COLLECTION, sci::GET_UNDO_COLLECTION, 1),
    (sci::SET_TAB_DRAW_MODE, sci::GET_TAB_DRAW_MODE, 0),
    (sci::SET_CARET_PERIOD, sci::GET_CARET_PERIOD, 500),
    (sci::SET_WHITESPACE_SIZE, sci::GET_WHITESPACE_SIZE, 1),
    (sci::AUTO_C_SET_SEPARATOR, sci::AUTO_C_GET_SEPARATOR, 32),
    (
        sci::AUTO_C_SET_CANCEL_AT_START,
        sci::AUTO_C_GET_CANCEL_AT_START,
        1,
    ),
    (
        sci::AUTO_C_SET_CHOOSE_SINGLE,
        sci::AUTO_C_GET_CHOOSE_SINGLE,
        0,
    ),
    (sci::AUTO_C_SET_IGNORE_CASE, sci::AUTO_C_GET_IGNORE_CASE, 0),
    (sci::AUTO_C_SET_AUTO_HIDE, sci::AUTO_C_GET_AUTO_HIDE, 1),
    (sci::AUTO_C_SET_OPTIONS, sci::AUTO_C_GET_OPTIONS, 0),
    (
        sci::AUTO_C_SET_DROP_REST_OF_WORD,
        sci::AUTO_C_GET_DROP_REST_OF_WORD,
        0,
    ),
    (
        sci::AUTO_C_SET_TYPE_SEPARATOR,
        sci::AUTO_C_GET_TYPE_SEPARATOR,
        63,
    ),
    (sci::AUTO_C_SET_MAX_WIDTH, sci::AUTO_C_GET_MAX_WIDTH, 0),
    (sci::AUTO_C_SET_MAX_HEIGHT, sci::AUTO_C_GET_MAX_HEIGHT, 9),
    (sci::SET_INDENT, sci::GET_INDENT, 0),
    (sci::SET_H_SCROLL_BAR, sci::GET_H_SCROLL_BAR, 1),
    (sci::SET_INDENTATION_GUIDES, sci::GET_INDENTATION_GUIDES, 0),
    (sci::SET_HIGHLIGHT_GUIDE, sci::GET_HIGHLIGHT_GUIDE, 0),
    (
        sci::SET_PRINT_MAGNIFICATION,
        sci::GET_PRINT_MAGNIFICATION,
        0,
    ),
    (sci::SET_PRINT_COLOUR_MODE, sci::GET_PRINT_COLOUR_MODE, 0),
    (sci::SET_CARET_WIDTH, sci::GET_CARET_WIDTH, 1),
    (sci::SET_AUTOMATIC_FOLD, sci::GET_AUTOMATIC_FOLD, 0),
    (sci::SET_TAB_INDENTS, sci::GET_TAB_INDENTS, 1),
    (
        sci::SET_BACK_SPACE_UN_INDENTS,
        sci::GET_BACK_SPACE_UN_INDENTS,
        0,
    ),
    (
        sci::SET_MOUSE_DWELL_TIME,
        sci::GET_MOUSE_DWELL_TIME,
        10000000,
    ),
    (sci::SET_WRAP_VISUAL_FLAGS, sci::GET_WRAP_VISUAL_FLAGS, 0),
    (
        sci::SET_WRAP_VISUAL_FLAGS_LOCATION,
        sci::GET_WRAP_VISUAL_FLAGS_LOCATION,
        0,
    ),
    (sci::SET_WRAP_START_INDENT, sci::GET_WRAP_START_INDENT, 0),
    (sci::SET_WRAP_INDENT_MODE, sci::GET_WRAP_INDENT_MODE, 0),
    (sci::SET_LAYOUT_CACHE, sci::GET_LAYOUT_CACHE, 1),
    (sci::SET_SCROLL_WIDTH, sci::GET_SCROLL_WIDTH, 2000),
    (
        sci::SET_SCROLL_WIDTH_TRACKING,
        sci::GET_SCROLL_WIDTH_TRACKING,
        0,
    ),
    (sci::SET_END_AT_LAST_LINE, sci::GET_END_AT_LAST_LINE, 1),
    (sci::SET_V_SCROLL_BAR, sci::GET_V_SCROLL_BAR, 1),
    (sci::SET_FONT_QUALITY, sci::GET_FONT_QUALITY, 0),
    (sci::SET_MULTI_PASTE, sci::GET_MULTI_PASTE, 0),
    (sci::SET_PHASES_DRAW, sci::GET_PHASES_DRAW, 1),
    (sci::SET_MOD_EVENT_MASK, sci::GET_MOD_EVENT_MASK, 8388607),
    (sci::SET_EDGE_COLUMN, sci::GET_EDGE_COLUMN, 0),
    (sci::SET_EDGE_MODE, sci::GET_EDGE_MODE, 0),
    (sci::SET_EDGE_COLOUR, sci::GET_EDGE_COLOUR, 12632256),
    (
        sci::SET_MOUSE_DOWN_CAPTURES,
        sci::GET_MOUSE_DOWN_CAPTURES,
        1,
    ),
    (
        sci::SET_MOUSE_WHEEL_CAPTURES,
        sci::GET_MOUSE_WHEEL_CAPTURES,
        1,
    ),
    (sci::SET_CURSOR, sci::GET_CURSOR, -1),
    (
        sci::SET_CONTROL_CHAR_SYMBOL,
        sci::GET_CONTROL_CHAR_SYMBOL,
        0,
    ),
    (sci::SET_X_OFFSET, sci::GET_X_OFFSET, 0),
    (sci::SET_SELECTION_MODE, sci::GET_SELECTION_MODE, 0),
    (sci::SET_CARET_STICKY, sci::GET_CARET_STICKY, 0),
    (
        sci::SET_PASTE_CONVERT_ENDINGS,
        sci::GET_PASTE_CONVERT_ENDINGS,
        1,
    ),
    (
        sci::SET_CARET_LINE_BACK_ALPHA,
        sci::GET_CARET_LINE_BACK_ALPHA,
        256,
    ),
    (sci::SET_CARET_STYLE, sci::GET_CARET_STYLE, 1),
    (sci::SET_POSITION_CACHE, sci::GET_POSITION_CACHE, 1024),
    (sci::SET_EXTRA_ASCENT, sci::GET_EXTRA_ASCENT, 0),
    (sci::SET_EXTRA_DESCENT, sci::GET_EXTRA_DESCENT, 0),
    (
        sci::MARGIN_SET_STYLE_OFFSET,
        sci::MARGIN_GET_STYLE_OFFSET,
        0,
    ),
    (sci::SET_MARGIN_OPTIONS, sci::GET_MARGIN_OPTIONS, 0),
    (sci::ANNOTATION_SET_VISIBLE, sci::ANNOTATION_GET_VISIBLE, 0),
    (
        sci::ANNOTATION_SET_STYLE_OFFSET,
        sci::ANNOTATION_GET_STYLE_OFFSET,
        0,
    ),
    (sci::SET_MULTIPLE_SELECTION, sci::GET_MULTIPLE_SELECTION, 0),
    (
        sci::SET_ADDITIONAL_SELECTION_TYPING,
        sci::GET_ADDITIONAL_SELECTION_TYPING,
        0,
    ),
    (
        sci::SET_ADDITIONAL_CARETS_BLINK,
        sci::GET_ADDITIONAL_CARETS_BLINK,
        1,
    ),
    (
        sci::SET_ADDITIONAL_CARETS_VISIBLE,
        sci::GET_ADDITIONAL_CARETS_VISIBLE,
        1,
    ),
    (
        sci::SET_VIRTUAL_SPACE_OPTIONS,
        sci::GET_VIRTUAL_SPACE_OPTIONS,
        0,
    ),
    (
        sci::SET_RECTANGULAR_SELECTION_MODIFIER,
        sci::GET_RECTANGULAR_SELECTION_MODIFIER,
        2,
    ),
    (
        sci::SET_ADDITIONAL_SEL_ALPHA,
        sci::GET_ADDITIONAL_SEL_ALPHA,
        256,
    ),
    (
        sci::SET_ADDITIONAL_CARET_FORE,
        sci::GET_ADDITIONAL_CARET_FORE,
        0,
    ),
    (sci::SET_IDENTIFIER, sci::GET_IDENTIFIER, 0),
    (sci::SET_TECHNOLOGY, sci::GET_TECHNOLOGY, 0),
    (
        sci::SET_CARET_LINE_VISIBLE_ALWAYS,
        sci::GET_CARET_LINE_VISIBLE_ALWAYS,
        0,
    ),
    (
        sci::SET_LINE_END_TYPES_ALLOWED,
        sci::GET_LINE_END_TYPES_ALLOWED,
        0,
    ),
    (sci::SET_IDLE_STYLING, sci::GET_IDLE_STYLING, 0),
    (sci::SET_SEL_EOL_FILLED, sci::GET_SEL_EOL_FILLED, 0),
    (sci::SET_SEL_ALPHA, sci::GET_SEL_ALPHA, 256),
    (sci::SET_CARET_LINE_VISIBLE, sci::GET_CARET_LINE_VISIBLE, 0),
    (sci::SET_CARET_LINE_BACK, sci::GET_CARET_LINE_BACK, 0),
    (sci::SET_CARET_LINE_FRAME, sci::GET_CARET_LINE_FRAME, 0),
    (sci::SET_CARET_FORE, sci::GET_CARET_FORE, 0),
    (
        sci::AUTO_C_SET_CASE_INSENSITIVE_BEHAVIOUR,
        sci::AUTO_C_GET_CASE_INSENSITIVE_BEHAVIOUR,
        0,
    ),
    (sci::AUTO_C_SET_MULTI, sci::AUTO_C_GET_MULTI, 0),
    (sci::AUTO_C_SET_ORDER, sci::AUTO_C_GET_ORDER, 0),
    (
        sci::SET_MOUSE_SELECTION_RECTANGULAR_SWITCH,
        sci::GET_MOUSE_SELECTION_RECTANGULAR_SWITCH,
        0,
    ),
    (
        sci::SET_MOVE_EXTENDS_SELECTION,
        sci::GET_MOVE_EXTENDS_SELECTION,
        0,
    ),
    (sci::SET_COMMAND_EVENTS, sci::GET_COMMAND_EVENTS, 1),
    (sci::SET_MARGINS, sci::GET_MARGINS, 5),
    (sci::SET_STYLE_BITS, sci::GET_STYLE_BITS, 8),
    (sci::SET_KEYS_UNICODE, sci::GET_KEYS_UNICODE, 1),
    (sci::SET_TWO_PHASE_DRAW, sci::GET_TWO_PHASE_DRAW, 1),
    (sci::SET_LAYOUT_THREADS, sci::GET_LAYOUT_THREADS, 1),
    (
        sci::EOL_ANNOTATION_SET_VISIBLE,
        sci::EOL_ANNOTATION_GET_VISIBLE,
        0,
    ),
    (
        sci::EOL_ANNOTATION_SET_STYLE_OFFSET,
        sci::EOL_ANNOTATION_GET_STYLE_OFFSET,
        0,
    ),
    (sci::SET_DRAG_DROP_ENABLED, sci::GET_DRAG_DROP_ENABLED, 1),
    (sci::SET_IME_INTERACTION, sci::GET_IME_INTERACTION, 0),
    (sci::SET_TAB_MINIMUM_WIDTH, sci::GET_TAB_MINIMUM_WIDTH, 1),
    (sci::HIDE_SELECTION, sci::GET_SELECTION_HIDDEN, 0),
    (sci::SET_BUFFERED_DRAW, sci::GET_BUFFERED_DRAW, 1),
    (sci::SET_PRINT_WRAP_MODE, sci::GET_PRINT_WRAP_MODE, 1),
    (
        sci::FOLD_DISPLAY_TEXT_SET_STYLE,
        sci::FOLD_DISPLAY_TEXT_GET_STYLE,
        0,
    ),
    (sci::SET_CHANGE_HISTORY, sci::GET_CHANGE_HISTORY, 0),
    (sci::SET_SELECTION_LAYER, sci::GET_SELECTION_LAYER, 0),
    (sci::SET_CARET_LINE_LAYER, sci::GET_CARET_LINE_LAYER, 0),
];

const KEYED_VALUES: &[(u32, u32, i64)] = &[
    (sci::SET_MARGIN_TYPE_N, sci::GET_MARGIN_TYPE_N, 0),
    (sci::SET_MARGIN_WIDTH_N, sci::GET_MARGIN_WIDTH_N, 0),
    (sci::SET_MARGIN_MASK_N, sci::GET_MARGIN_MASK_N, 0),
    (sci::SET_MARGIN_SENSITIVE_N, sci::GET_MARGIN_SENSITIVE_N, 0),
    (sci::SET_MARGIN_CURSOR_N, sci::GET_MARGIN_CURSOR_N, 0),
    (sci::SET_MARGIN_BACK_N, sci::GET_MARGIN_BACK_N, 0),
    (sci::STYLE_SET_BOLD, sci::STYLE_GET_BOLD, 0),
    (sci::STYLE_SET_ITALIC, sci::STYLE_GET_ITALIC, 0),
    (sci::STYLE_SET_SIZE, sci::STYLE_GET_SIZE, 10),
    (sci::STYLE_SET_EOL_FILLED, sci::STYLE_GET_EOL_FILLED, 0),
    (sci::STYLE_SET_UNDERLINE, sci::STYLE_GET_UNDERLINE, 0),
    (sci::STYLE_SET_CASE, sci::STYLE_GET_CASE, 0),
    (
        sci::STYLE_SET_SIZE_FRACTIONAL,
        sci::STYLE_GET_SIZE_FRACTIONAL,
        1000,
    ),
    (sci::STYLE_SET_WEIGHT, sci::STYLE_GET_WEIGHT, 400),
    (
        sci::STYLE_SET_CHARACTER_SET,
        sci::STYLE_GET_CHARACTER_SET,
        1,
    ),
    (sci::STYLE_SET_VISIBLE, sci::STYLE_GET_VISIBLE, 1),
    (sci::STYLE_SET_CHANGEABLE, sci::STYLE_GET_CHANGEABLE, 1),
    (sci::STYLE_SET_HOT_SPOT, sci::STYLE_GET_HOT_SPOT, 0),
    (
        sci::STYLE_SET_CHECK_MONOSPACED,
        sci::STYLE_GET_CHECK_MONOSPACED,
        0,
    ),
    (sci::STYLE_SET_STRETCH, sci::STYLE_GET_STRETCH, 5),
    (sci::MARKER_SET_LAYER, sci::MARKER_GET_LAYER, 0),
    (sci::INDIC_SET_UNDER, sci::INDIC_GET_UNDER, 0),
    (sci::INDIC_SET_HOVER_STYLE, sci::INDIC_GET_HOVER_STYLE, 0),
    (sci::INDIC_SET_HOVER_FORE, sci::INDIC_GET_HOVER_FORE, 0),
    (sci::INDIC_SET_FLAGS, sci::INDIC_GET_FLAGS, 0),
    (
        sci::INDIC_SET_STROKE_WIDTH,
        sci::INDIC_GET_STROKE_WIDTH,
        100,
    ),
    (
        sci::INDIC_SET_OUTLINE_ALPHA,
        sci::INDIC_GET_OUTLINE_ALPHA,
        50,
    ),
    (sci::SET_LINE_STATE, sci::GET_LINE_STATE, 0),
    (sci::MARGIN_SET_STYLE, sci::MARGIN_GET_STYLE, 0),
    (sci::ANNOTATION_SET_STYLE, sci::ANNOTATION_GET_STYLE, 0),
    (
        sci::EOL_ANNOTATION_SET_STYLE,
        sci::EOL_ANNOTATION_GET_STYLE,
        0,
    ),
    (sci::SET_ELEMENT_COLOUR, sci::GET_ELEMENT_COLOUR, 0),
];

const GLOBAL_TEXTS: &[(u32, u32)] = &[
    (sci::SET_WORD_CHARS, sci::GET_WORD_CHARS),
    (sci::SET_WHITESPACE_CHARS, sci::GET_WHITESPACE_CHARS),
    (sci::SET_PUNCTUATION_CHARS, sci::GET_PUNCTUATION_CHARS),
    (sci::SET_COPY_SEPARATOR, sci::GET_COPY_SEPARATOR),
    (
        sci::SET_DEFAULT_FOLD_DISPLAY_TEXT,
        sci::GET_DEFAULT_FOLD_DISPLAY_TEXT,
    ),
];

const KEYED_TEXTS: &[(u32, u32)] = &[
    (sci::STYLE_SET_FONT, sci::STYLE_GET_FONT),
    (sci::MARGIN_SET_TEXT, sci::MARGIN_GET_TEXT),
    (sci::ANNOTATION_SET_TEXT, sci::ANNOTATION_GET_TEXT),
    (sci::EOL_ANNOTATION_SET_TEXT, sci::EOL_ANNOTATION_GET_TEXT),
];

const DEFAULT_WORD_CHARS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ_abcdefghijklmnopqrstuvwxyz";

pub fn number(cx: &Context<'_>, getter: u32, key: i64) -> Option<i64> {
    cx.state.numbers.get(&(getter, key)).copied()
}

pub fn handle(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    explicit(cx, request)
        .or_else(|| stored_numbers(cx, request))
        .or_else(|| stored_texts(cx, request))
}

fn explicit(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    let (w, l) = (request.wparam, request.lparam);
    let (foreground, background) = cx.port.default_colors();
    match request.message {
        sci::GET_CODE_PAGE => value(sci::CP_UTF8),
        sci::GET_STATUS => value(cx.state.status),
        sci::SET_STATUS => {
            cx.state.status = w;
            done()
        }
        sci::STYLE_GET_FORE => {
            value(number(cx, sci::STYLE_GET_FORE, w).unwrap_or(foreground.into()))
        }
        sci::STYLE_GET_BACK => {
            value(number(cx, sci::STYLE_GET_BACK, w).unwrap_or(background.into()))
        }
        sci::STYLE_SET_FORE => store(cx, sci::STYLE_GET_FORE, w, l),
        sci::STYLE_SET_BACK => store(cx, sci::STYLE_GET_BACK, w, l),
        sci::STYLE_CLEAR_ALL | sci::STYLE_RESET_DEFAULT => {
            let keep = i64::from(sci::STYLE_DEFAULT);
            let resets = request.message == sci::STYLE_RESET_DEFAULT;
            let is_style = |getter: u32| {
                (sci::STYLE_GET_FORE..=sci::STYLE_GET_HOT_SPOT).contains(&getter)
                    || getter == sci::STYLE_GET_SIZE_FRACTIONAL
                    || getter == sci::STYLE_GET_WEIGHT
            };
            let affected = |key: i64| (key == keep) == resets;
            cx.state
                .numbers
                .retain(|&(getter, key), _| !(is_style(getter) && affected(key)));
            cx.state
                .texts
                .retain(|&(getter, key), _| !(is_style(getter) && affected(key)));
            done()
        }
        sci::INDIC_SET_STYLE => indicator(cx, w, sci::INDIC_GET_STYLE, l),
        sci::INDIC_SET_FORE => indicator(cx, w, sci::INDIC_GET_FORE, l),
        sci::INDIC_SET_ALPHA => indicator(cx, w, sci::INDIC_GET_ALPHA, l),
        sci::INDIC_GET_STYLE | sci::INDIC_GET_FORE => {
            value(number(cx, request.message, w).unwrap_or(0))
        }
        sci::INDIC_GET_ALPHA => value(number(cx, request.message, w).unwrap_or(30)),
        sci::MARKER_DEFINE => marker(cx, w, sci::MARKER_SYMBOL_DEFINED, l),
        sci::MARKER_SET_FORE => marker(cx, w, sci::MARKER_SET_FORE, l),
        sci::MARKER_SET_BACK => marker(cx, w, sci::MARKER_SET_BACK, l),
        sci::MARKER_SYMBOL_DEFINED => value(number(cx, request.message, w).unwrap_or(0)),
        sci::SET_MARGIN_LEFT => store(cx, sci::GET_MARGIN_LEFT, 0, l),
        sci::SET_MARGIN_RIGHT => store(cx, sci::GET_MARGIN_RIGHT, 0, l),
        sci::GET_MARGIN_LEFT | sci::GET_MARGIN_RIGHT => {
            value(number(cx, request.message, 0).unwrap_or(1))
        }
        sci::GET_MAX_LINE_STATE => value(cx.line_count()),
        sci::ANNOTATION_SET_TEXT => {
            if let Some(line) = cx.valid_line(w) {
                let text = lossy(&request.text).into_owned();
                let shown = (!text.is_empty()).then_some(text.as_str());
                cx.port.set_annotation(cx.view, line, shown);
                store_text(cx, sci::ANNOTATION_GET_TEXT, w, text);
            }
            done()
        }
        sci::ANNOTATION_CLEAR_ALL => {
            let lines: Vec<i64> = cx
                .state
                .texts
                .extract_if(|&(getter, _), _| getter == sci::ANNOTATION_GET_TEXT)
                .map(|((_, line), _)| line)
                .collect();
            for line in lines {
                if let Some(line) = cx.valid_line(line) {
                    cx.port.set_annotation(cx.view, line, None);
                }
            }
            done()
        }
        sci::ANNOTATION_GET_LINES => value(
            cx.state
                .texts
                .get(&(sci::ANNOTATION_GET_TEXT, w))
                .map_or(0, |text| text.lines().count()),
        ),
        sci::MARGIN_TEXT_CLEAR_ALL => {
            cx.state
                .texts
                .retain(|&(getter, _), _| getter != sci::MARGIN_GET_TEXT);
            done()
        }
        sci::EOL_ANNOTATION_CLEAR_ALL => {
            cx.state
                .texts
                .retain(|&(getter, _), _| getter != sci::EOL_ANNOTATION_GET_TEXT);
            done()
        }
        sci::GET_WORD_CHARS => {
            let set = cx.state.texts.get(&(sci::GET_WORD_CHARS, 0));
            let set = set.map_or(DEFAULT_WORD_CHARS, String::as_str).to_owned();
            text_reply(request, set)
        }
        sci::SET_CHARS_DEFAULT => {
            for getter in [
                sci::GET_WORD_CHARS,
                sci::GET_WHITESPACE_CHARS,
                sci::GET_PUNCTUATION_CHARS,
            ] {
                cx.state.texts.remove(&(getter, 0));
            }
            done()
        }
        sci::SET_PROPERTY => {
            let key = property_key(request);
            let text = lossy(request.extra.first().map_or(&[], Vec::as_slice)).into_owned();
            store_text(cx, sci::GET_PROPERTY, key, text);
            done()
        }
        sci::GET_PROPERTY | sci::GET_PROPERTY_EXPANDED => {
            let key = (sci::GET_PROPERTY, property_key(request));
            let text = cx.state.texts.get(&key).cloned().unwrap_or_default();
            text_reply(request, text)
        }
        sci::GET_PROPERTY_INT => {
            let key = (sci::GET_PROPERTY, property_key(request));
            let parsed = cx.state.texts.get(&key).and_then(|text| text.parse().ok());
            value(parsed.unwrap_or(l))
        }
        sci::ALLOCATE_EXTENDED_STYLES => value(256),
        sci::GET_LINE_END_TYPES_ACTIVE
        | sci::GET_LINE_END_TYPES_SUPPORTED
        | sci::GET_LEXER
        | sci::GET_DOC_POINTER
        | sci::CREATE_DOCUMENT
        | sci::GET_STYLE_BITS_NEEDED => value(match request.message {
            sci::GET_STYLE_BITS_NEEDED => 8,
            _ => 0,
        }),
        sci::NULL
        | sci::SET_CODE_PAGE
        | sci::ALLOCATE
        | sci::ALLOCATE_LINES
        | sci::ALLOCATE_LINE_CHARACTER_INDEX
        | sci::RELEASE_LINE_CHARACTER_INDEX
        | sci::RELEASE_ALL_EXTENDED_STYLES
        | sci::COLOURISE
        | sci::CHANGE_LEXER_STATE
        | sci::CLEAR_DOCUMENT_STYLE
        | sci::USE_POP_UP
        | sci::ASSIGN_CMD_KEY
        | sci::CLEAR_CMD_KEY
        | sci::CLEAR_ALL_CMD_KEYS
        | sci::SET_SEL_FORE
        | sci::SET_SEL_BACK
        | sci::SET_WHITESPACE_FORE
        | sci::SET_WHITESPACE_BACK
        | sci::SET_FOLD_MARGIN_COLOUR
        | sci::SET_FOLD_MARGIN_HI_COLOUR
        | sci::SET_FOLD_FLAGS
        | sci::SET_X_CARET_POLICY
        | sci::SET_Y_CARET_POLICY
        | sci::SET_VISIBLE_POLICY
        | sci::MARKER_SET_BACK_SELECTED
        | sci::MARKER_ENABLE_HIGHLIGHT
        | sci::MARKER_SET_ALPHA
        | sci::MARKER_DEFINE_PIXMAP
        | sci::MARKER_DEFINE_RGBA_IMAGE
        | sci::REGISTER_IMAGE
        | sci::REGISTER_RGBA_IMAGE
        | sci::CLEAR_REGISTERED_IMAGES
        | sci::RGBA_IMAGE_SET_WIDTH
        | sci::RGBA_IMAGE_SET_HEIGHT
        | sci::RGBA_IMAGE_SET_SCALE
        | sci::BRACE_HIGHLIGHT_INDICATOR
        | sci::BRACE_BAD_LIGHT_INDICATOR
        | sci::AUTO_C_STOPS
        | sci::AUTO_C_SELECT
        | sci::AUTO_C_SET_FILL_UPS
        | sci::CALL_TIP_SET_BACK
        | sci::CALL_TIP_SET_FORE
        | sci::CALL_TIP_SET_FORE_HLT
        | sci::CALL_TIP_USE_STYLE
        | sci::CALL_TIP_SET_POSITION
        | sci::SET_ADDITIONAL_SEL_FORE
        | sci::SET_ADDITIONAL_SEL_BACK
        | sci::SET_HOTSPOT_ACTIVE_FORE
        | sci::SET_HOTSPOT_ACTIVE_BACK
        | sci::SET_HOTSPOT_ACTIVE_UNDERLINE
        | sci::ADD_REF_DOCUMENT
        | sci::RELEASE_DOCUMENT
        | sci::ADD_UNDO_ACTION
        | sci::CLEAR_REPRESENTATION
        | sci::START_RECORD
        | sci::STOP_RECORD => done(),
        _ => None,
    }
}

fn property_key(request: &Request) -> i64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    request.text.hash(&mut hasher);
    hasher.finish() as i64
}

fn store(cx: &mut Context<'_>, getter: u32, key: i64, number: i64) -> Option<Reply> {
    let values = &mut cx.state.numbers;
    if values.len() < MAX_STORED_VALUES || values.contains_key(&(getter, key)) {
        values.insert((getter, key), number);
    }
    done()
}

fn store_text(cx: &mut Context<'_>, getter: u32, key: i64, text: String) {
    let texts = &mut cx.state.texts;
    if texts.len() < MAX_STORED_VALUES || texts.contains_key(&(getter, key)) {
        texts.insert((getter, key), text);
    }
}

fn indicator(cx: &mut Context<'_>, id: i64, getter: u32, number_value: i64) -> Option<Reply> {
    store(cx, getter, id, number_value);
    let appearance = Appearance::Indicator {
        id: id as u32,
        style: number(cx, sci::INDIC_GET_STYLE, id).unwrap_or(0),
        color: number(cx, sci::INDIC_GET_FORE, id).unwrap_or(0) as u32,
        alpha: number(cx, sci::INDIC_GET_ALPHA, id).unwrap_or(30) as u8,
    };
    cx.port.set_appearance(cx.view, appearance);
    done()
}

fn marker(cx: &mut Context<'_>, id: i64, slot: u32, number_value: i64) -> Option<Reply> {
    store(cx, slot, id, number_value);
    let appearance = Appearance::Marker {
        id: id as u32,
        symbol: number(cx, sci::MARKER_SYMBOL_DEFINED, id).unwrap_or(0),
        foreground: number(cx, sci::MARKER_SET_FORE, id).unwrap_or(0) as u32,
        background: number(cx, sci::MARKER_SET_BACK, id).unwrap_or(0xffffff) as u32,
    };
    cx.port.set_appearance(cx.view, appearance);
    done()
}

fn stored_numbers(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    let (w, l) = (request.wparam, request.lparam);
    for (table, keyed) in [(GLOBAL_VALUES, false), (KEYED_VALUES, true)] {
        for &(setter, getter, default) in table {
            let (key, new) = if keyed { (w, l) } else { (0, w) };
            if request.message == setter {
                return store(cx, getter, key, new);
            }
            if request.message == getter {
                return value(number(cx, getter, key).unwrap_or(default));
            }
        }
    }
    None
}

fn stored_texts(cx: &mut Context<'_>, request: &Request) -> Option<Reply> {
    for (table, keyed) in [(GLOBAL_TEXTS, false), (KEYED_TEXTS, true)] {
        for &(setter, getter) in table {
            let key = if keyed { request.wparam } else { 0 };
            if request.message == setter {
                store_text(cx, getter, key, lossy(&request.text).into_owned());
                return done();
            }
            if request.message == getter {
                let text = cx.state.texts.get(&(getter, key));
                return text_reply(request, text.cloned().unwrap_or_default());
            }
        }
    }
    None
}
