mod support;

use bytepad_plugin_api::protocol::{Reply, Request, Target};
use bytepad_plugin_api::{
    Adapter, AdapterConfig, EditorNotification, Eol, HostCommand, Language, ViewId,
    host_messages as msg, sci,
};
use support::FakeEditor;

struct Bench {
    adapter: Adapter,
    editor: FakeEditor,
}

impl Bench {
    fn new(text: &str) -> Self {
        Self {
            adapter: Adapter::new(AdapterConfig {
                plugins_dir: "/opt/app/plugins/".into(),
                config_dir: "/cfg".into(),
                app_path: "/opt/app/bytepad".into(),
                ..AdapterConfig::default()
            }),
            editor: FakeEditor::new("/tmp/dir/file.tar.rs", text),
        }
    }

    fn call(&mut self, request: Request) -> Reply {
        self.adapter.handle(&mut self.editor, &request)
    }

    fn sci(&mut self, message: u32, wparam: i64, lparam: i64) -> i64 {
        self.sci_text(message, wparam, lparam, "").value
    }

    fn sci_text(&mut self, message: u32, wparam: i64, lparam: i64, text: &str) -> Reply {
        self.call(Request {
            target: Target::Main,
            message,
            wparam,
            lparam,
            text: text.into(),
            ..Request::default()
        })
    }

    fn host(&mut self, message: u32, wparam: i64, lparam: i64, text: &str) -> Reply {
        self.call(Request {
            message,
            wparam,
            lparam,
            text: text.into(),
            ..Request::default()
        })
    }

    fn read(&mut self, message: u32, wparam: i64) -> String {
        String::from_utf8(self.sci_text(message, wparam, 1, "").data).unwrap()
    }

    fn text(&self) -> &str {
        &self.editor.doc().text
    }
}

#[test]
fn reads_text_and_lines() {
    let mut bench = Bench::new("ab\r\ncdé\nend");
    assert_eq!(bench.sci(sci::GET_LENGTH, 0, 0), 12);
    assert_eq!(bench.sci(sci::GET_LINE_COUNT, 0, 0), 3);
    assert_eq!(bench.read(sci::GET_TEXT, 100), "ab\r\ncdé\nend");
    assert_eq!(bench.read(sci::GET_TEXT, 7), "ab\r\ncd");
    assert_eq!(bench.read(sci::GET_LINE, 1), "cdé\n");
    assert_eq!(bench.sci(sci::GET_LINE_END_POSITION, 0, 0), 2);
    assert_eq!(bench.sci(sci::GET_LINE_END_POSITION, 1, 0), 8);
    assert_eq!(bench.sci(sci::POSITION_FROM_LINE, 2, 0), 9);
    assert_eq!(bench.sci(sci::POSITION_FROM_LINE, 3, 0), 12);
    assert_eq!(bench.sci(sci::POSITION_FROM_LINE, 4, 0), -1);
    assert_eq!(bench.sci(sci::LINE_LENGTH, 0, 0), 4);
    assert_eq!(bench.sci(sci::GET_CHAR_AT, 0, 0), 97);
    assert_eq!(bench.sci(sci::GET_CHAR_AT, 6, 0), i64::from(0xc3u8 as i8));
    assert_eq!(bench.sci(sci::GET_CHAR_AT, 7, 0), i64::from(0xa9u8 as i8));
    assert_eq!(bench.sci(sci::GET_CHAR_AT, 500, 0), 0);
    assert_eq!(bench.sci(sci::POSITION_AFTER, 2, 0), 4);
    assert_eq!(bench.sci(sci::POSITION_BEFORE, 4, 0), 2);
    assert_eq!(bench.sci(sci::POSITION_AFTER, 6, 0), 8);
    assert_eq!(bench.sci(sci::POSITION_RELATIVE, 4, 3), 8);
    assert_eq!(bench.sci(sci::POSITION_RELATIVE, 8, -2), 5);
    assert_eq!(bench.sci(sci::COUNT_CHARACTERS, 4, 8), 3);
    assert_eq!(bench.sci(sci::GET_CODE_PAGE, 0, 0), 65001);
}

#[test]
fn edits_and_moves_the_caret() {
    let mut bench = Bench::new("hello world");
    bench.sci(sci::SET_SEL, 0, 5);
    assert_eq!(bench.read(sci::GET_SEL_TEXT, 0), "hello");
    bench.sci_text(sci::REPLACE_SEL, 0, 0, "bye");
    assert_eq!(bench.text(), "bye world");
    assert_eq!(bench.sci(sci::GET_CURRENT_POS, 0, 0), 3);
    bench.sci_text(sci::ADD_TEXT, 1, 0, "!");
    bench.sci_text(sci::APPEND_TEXT, 1, 0, "?");
    bench.sci_text(sci::INSERT_TEXT, 0, 0, ">");
    assert_eq!(bench.text(), ">bye! world?");
    bench.sci(sci::DELETE_RANGE, 0, 1);
    assert_eq!(bench.text(), "bye! world?");
    bench.sci(sci::UNDO, 0, 0);
    assert_eq!(bench.text(), ">bye! world?");
    bench.sci(sci::REDO, 0, 0);
    assert_eq!(bench.text(), "bye! world?");
    bench.sci(sci::SET_READ_ONLY, 1, 0);
    bench.sci(sci::CLEAR_ALL, 0, 0);
    assert_eq!(bench.text(), "bye! world?");
}

#[test]
fn hostile_arguments_are_clamped() {
    let mut bench = Bench::new("é\nü");
    for message in 2000..3010 {
        for (wparam, lparam) in [
            (i64::MIN, i64::MAX),
            (i64::MAX, i64::MIN),
            (-1, -1),
            (1, 1),
            (4, 3),
        ] {
            bench.editor.documents[0].text = "é\nü".into();
            bench.editor.documents[0].selections = vec![(0, 2)];
            bench.editor.documents[0].main = 0;
            bench.call(Request {
                target: Target::Second,
                message,
                wparam,
                lparam,
                range: (wparam, lparam),
                text: vec![0xff, b'a'],
                extra: Vec::new(),
            });
        }
    }
    for message in msg::FIRST..msg::LAST {
        for (wparam, lparam) in [(i64::MIN, i64::MAX), (-1, -1), (1, 1)] {
            bench.editor.active = 0;
            bench.host(message, wparam, lparam, "x");
        }
    }
}

#[test]
fn selections_follow_native_semantics() {
    let mut bench = Bench::new("one two three");
    bench.sci(sci::SET_SEL, 4, -1);
    assert_eq!(bench.sci(sci::GET_SELECTION_START, 0, 0), 4);
    assert_eq!(bench.sci(sci::GET_SELECTION_END, 0, 0), 13);
    bench.sci(sci::SET_SEL, -1, 2);
    assert_eq!(bench.sci(sci::GET_ANCHOR, 0, 0), 2);
    bench.sci(sci::SET_SELECTION, 3, 0);
    bench.sci(sci::ADD_SELECTION, 7, 4);
    assert_eq!(bench.sci(sci::GET_SELECTIONS, 0, 0), 2);
    assert_eq!(bench.sci(sci::GET_MAIN_SELECTION, 0, 0), 1);
    assert_eq!(bench.sci(sci::GET_SELECTION_N_START, 1, 0), 4);
    assert_eq!(bench.sci(sci::GET_SELECTION_N_CARET, 1, 0), 7);
    assert_eq!(bench.read(sci::GET_SEL_TEXT, 0), "onetwo");
    bench.sci(sci::UPPER_CASE, 0, 0);
    assert_eq!(bench.text(), "ONE TWO three");
    bench.sci(sci::DROP_SELECTION_N, 0, 0);
    assert_eq!(bench.sci(sci::GET_SELECTIONS, 0, 0), 1);
}

#[test]
fn rectangular_selection_spans_lines() {
    let mut bench = Bench::new("abcd\nefgh\nijkl");
    bench.sci(sci::SET_RECTANGULAR_SELECTION_ANCHOR, 1, 0);
    bench.sci(sci::SET_RECTANGULAR_SELECTION_CARET, 13, 0);
    assert_eq!(
        bench.editor.doc().selections,
        vec![(1, 3), (6, 8), (11, 13)]
    );
}

#[test]
fn searches_in_the_target() {
    let mut bench = Bench::new("foo Foo food foo");
    let search = |bench: &mut Bench, flags, from, to, pattern: &str| {
        bench.sci(sci::SET_SEARCH_FLAGS, flags, 0);
        bench.sci(sci::SET_TARGET_RANGE, from, to);
        bench.sci_text(sci::SEARCH_IN_TARGET, 0, 0, pattern).value
    };
    assert_eq!(search(&mut bench, 0, 1, 16, "foo"), 4);
    assert_eq!(search(&mut bench, sci::FIND_MATCH_CASE, 1, 16, "foo"), 8);
    let whole = sci::FIND_MATCH_CASE | sci::FIND_WHOLE_WORD;
    assert_eq!(search(&mut bench, whole, 1, 16, "foo"), 13);
    assert_eq!(bench.sci(sci::GET_TARGET_END, 0, 0), 16);
    assert_eq!(search(&mut bench, sci::FIND_MATCH_CASE, 16, 0, "foo"), 13);
    assert_eq!(search(&mut bench, sci::FIND_MATCH_CASE, 15, 0, "foo"), 8);
    assert_eq!(search(&mut bench, 0, 0, 16, "zzz"), -1);
}

#[test]
fn literal_search_crosses_chunks() {
    let mut text = "é".repeat(40_000);
    text.insert_str(65_534, "needle");
    let mut bench = Bench::new(&text);
    bench.sci(sci::TARGET_WHOLE_DOCUMENT, 0, 0);
    let found = bench.sci_text(sci::SEARCH_IN_TARGET, 6, 0, "needle").value;
    assert_eq!(found, 65_534);
    bench.sci(sci::SET_TARGET_RANGE, text.len() as i64, 0);
    let found = bench.sci_text(sci::SEARCH_IN_TARGET, 6, 0, "NEEDLE").value;
    assert_eq!(found, 65_534);
}

#[test]
fn replaces_with_regex_groups() {
    let mut bench = Bench::new("a=1\r\nb=2\r\n");
    bench.sci(sci::SET_SEARCH_FLAGS, sci::FIND_REGEXP, 0);
    let mut start = 0;
    loop {
        let end = bench.sci(sci::GET_LENGTH, 0, 0);
        bench.sci(sci::SET_TARGET_RANGE, start, end);
        let pattern = r"^(\w)=(\d)$";
        if bench.sci_text(sci::SEARCH_IN_TARGET, -1, 0, pattern).value < 0 {
            break;
        }
        assert_eq!(bench.read(sci::GET_TAG, 1).len(), 1);
        bench.sci_text(sci::REPLACE_TARGET_RE, -1, 0, r"\2:$1");
        start = bench.sci(sci::GET_TARGET_END, 0, 0);
    }
    assert_eq!(bench.text(), "1:a\r\n2:b\r\n");
    bench.sci(sci::TARGET_WHOLE_DOCUMENT, 0, 0);
    assert_eq!(bench.sci_text(sci::SEARCH_IN_TARGET, -1, 0, "(").value, -1);
    assert_eq!(bench.sci(sci::GET_STATUS, 0, 0), 1001);
}

#[test]
fn regex_search_sees_plugin_and_editor_changes() {
    let mut bench = Bench::new("abc");
    bench.sci(sci::SET_SEARCH_FLAGS, sci::FIND_REGEXP, 0);
    bench.sci(sci::TARGET_WHOLE_DOCUMENT, 0, 0);
    assert_eq!(bench.sci_text(sci::SEARCH_IN_TARGET, -1, 0, "b").value, 1);
    bench.editor.doc_mut().text = "bca".into();
    bench.adapter.observe(&EditorNotification::Modified {
        view: ViewId::Main,
        position: 0,
        inserted: "bca".into(),
        deleted: "abc".into(),
        line: 0,
        origin: Default::default(),
    });
    bench.sci(sci::TARGET_WHOLE_DOCUMENT, 0, 0);
    assert_eq!(bench.sci_text(sci::SEARCH_IN_TARGET, -1, 0, "b").value, 0);
}

#[test]
fn character_pointer_is_sent_once_per_revision() {
    let mut bench = Bench::new("abc");
    let first = bench.sci_text(sci::GET_CHARACTER_POINTER, 0, 0, "");
    assert_eq!(first.data, b"abc");
    let second = bench.sci_text(sci::GET_CHARACTER_POINTER, first.value, 0, "");
    assert!(second.data.is_empty());
    bench.sci_text(sci::APPEND_TEXT, 1, 0, "d");
    let third = bench.sci_text(sci::GET_CHARACTER_POINTER, first.value, 0, "");
    assert_eq!(third.data, b"abcd");
}

#[test]
fn columns_and_indentation() {
    let mut bench = Bench::new("\tx\n  y");
    assert_eq!(bench.sci(sci::GET_COLUMN, 1, 0), 4);
    assert_eq!(bench.sci(sci::FIND_COLUMN, 0, 5), 2);
    assert_eq!(bench.sci(sci::GET_LINE_INDENTATION, 0, 0), 4);
    assert_eq!(bench.sci(sci::GET_LINE_INDENT_POSITION, 1, 0), 5);
    bench.sci(sci::SET_LINE_INDENTATION, 1, 4);
    assert_eq!(bench.text(), "\tx\n    y");
}

#[test]
fn words_braces_and_eols() {
    let mut bench = Bench::new("foo(bar(1), [2])\rx\n");
    assert_eq!(bench.sci(sci::WORD_START_POSITION, 6, 1), 4);
    assert_eq!(bench.sci(sci::WORD_END_POSITION, 5, 1), 7);
    assert_eq!(bench.sci(sci::IS_RANGE_WORD, 4, 7), 1);
    assert_eq!(bench.sci(sci::IS_RANGE_WORD, 4, 6), 0);
    assert_eq!(bench.sci(sci::BRACE_MATCH, 3, 0), 15);
    assert_eq!(bench.sci(sci::BRACE_MATCH, 15, 0), 3);
    assert_eq!(bench.sci(sci::BRACE_MATCH, 0, 0), -1);
    bench.sci(sci::CONVERT_EOLS, Eol::CrLf.code(), 0);
    assert_eq!(bench.text(), "foo(bar(1), [2])\r\nx\r\n");
}

#[test]
fn keyboard_commands_move_and_delete() {
    let mut bench = Bench::new("  one two\r\nthree");
    bench.sci(sci::VC_HOME, 0, 0);
    assert_eq!(bench.sci(sci::GET_CURRENT_POS, 0, 0), 2);
    bench.sci(sci::WORD_RIGHT_EXTEND, 0, 0);
    assert_eq!(bench.read(sci::GET_SEL_TEXT, 0), "one ");
    bench.sci(sci::LINE_END, 0, 0);
    bench.sci(sci::CLEAR, 0, 0);
    assert_eq!(bench.text(), "  one twothree");
    bench.sci(sci::DEL_WORD_LEFT, 0, 0);
    assert_eq!(bench.text(), "  one three");
    bench.sci(sci::LINE_CUT, 0, 0);
    assert_eq!(bench.text(), "");
    bench.sci(sci::PASTE, 0, 0);
    assert_eq!(bench.text(), "  one three");
    bench.sci(sci::LINE_DUPLICATE, 0, 0);
    assert_eq!(bench.editor.commands, [HostCommand::DuplicateLine]);
}

#[test]
fn markers_indicators_and_folds() {
    let mut bench = Bench::new("a\nb\nc\nd");
    let handle = bench.sci(sci::MARKER_ADD, 2, 20);
    assert_eq!(bench.sci(sci::MARKER_LINE_FROM_HANDLE, handle, 0), 2);
    assert_eq!(bench.sci(sci::MARKER_GET, 2, 0), 1 << 20);
    assert_eq!(bench.sci(sci::MARKER_NEXT, 0, 1 << 20), 2);
    assert_eq!(bench.sci(sci::MARKER_PREVIOUS, 1, 1 << 20), -1);
    bench.sci(sci::MARKER_DELETE_ALL, 20, 0);
    assert_eq!(bench.sci(sci::MARKER_NEXT, 0, 1 << 20), -1);

    bench.sci(sci::SET_INDICATOR_CURRENT, 9, 0);
    bench.sci(sci::INDICATOR_FILL_RANGE, 2, 3);
    assert_eq!(bench.sci(sci::INDICATOR_VALUE_AT, 9, 3), 1);
    assert_eq!(bench.sci(sci::INDICATOR_START, 9, 3), 2);
    assert_eq!(bench.sci(sci::INDICATOR_END, 9, 0), 2);
    assert_eq!(bench.sci(sci::INDICATOR_ALL_ON_FOR, 3, 0), 1 << 9);

    assert_eq!(bench.sci(sci::GET_FOLD_PARENT, 2, 0), 1);
    assert_eq!(bench.sci(sci::GET_LAST_CHILD, 0, -1), 2);
    bench.sci(sci::FOLD_ALL, 0, 0);
    assert_eq!(bench.sci(sci::GET_FOLD_EXPANDED, 1, 0), 0);
    assert_eq!(bench.sci(sci::CONTRACTED_FOLD_NEXT, 1, 0), 1);
}

#[test]
fn stored_values_round_trip() {
    let mut bench = Bench::new("");
    assert_eq!(bench.sci(sci::STYLE_GET_BACK, 5, 0), 0xffffff);
    bench.sci(sci::STYLE_SET_BACK, 5, 0x123456);
    assert_eq!(bench.sci(sci::STYLE_GET_BACK, 5, 0), 0x123456);
    bench.sci(sci::STYLE_CLEAR_ALL, 0, 0);
    assert_eq!(bench.sci(sci::STYLE_GET_BACK, 5, 0), 0xffffff);
    bench.sci(sci::SET_CARET_PERIOD, 7, 0);
    assert_eq!(bench.sci(sci::GET_CARET_PERIOD, 0, 0), 7);
    bench.sci_text(sci::STYLE_SET_FONT, 3, 0, "Mono");
    assert_eq!(bench.read(sci::STYLE_GET_FONT, 3), "Mono");
}

#[test]
fn completion_and_call_tips_reach_the_port() {
    let mut bench = Bench::new("ab");
    bench.sci(sci::GOTO_POS, 2, 0);
    bench.sci(sci::AUTO_C_SET_SEPARATOR, i64::from(b','), 0);
    bench.sci_text(sci::AUTO_C_SHOW, 2, 0, "abc?1,abd?2");
    let list = bench.editor.completion.clone().unwrap();
    assert_eq!(
        (list.typed, list.items),
        (2, vec!["abc".into(), "abd".into()])
    );
    assert_eq!(bench.sci(sci::AUTO_C_ACTIVE, 0, 0), 1);
    assert_eq!(bench.sci(sci::AUTO_C_POS_START, 0, 0), 0);
    bench.sci(sci::AUTO_C_CANCEL, 0, 0);
    assert!(bench.editor.completion.is_none());
    bench.sci_text(sci::CALL_TIP_SHOW, 1, 0, "f(x)");
    assert_eq!(bench.editor.call_tip, Some((1, "f(x)".into())));
}

#[test]
fn host_queries_describe_the_current_file() {
    let mut bench = Bench::new("let snake_case = 1;\nnext");
    bench.sci(sci::GOTO_POS, 7, 0);
    let mut read = |message| String::from_utf8(bench.host(message, 0, 1, "").data).unwrap();
    assert_eq!(read(msg::GET_FULL_CURRENT_PATH), "/tmp/dir/file.tar.rs");
    assert_eq!(read(msg::GET_CURRENT_DIRECTORY), "/tmp/dir");
    assert_eq!(read(msg::GET_FILE_NAME), "file.tar.rs");
    assert_eq!(read(msg::GET_NAME_PART), "file.tar");
    assert_eq!(read(msg::GET_EXTENSION), ".rs");
    assert_eq!(read(msg::GET_CURRENT_WORD), "snake_case");
    assert_eq!(read(msg::GET_CURRENT_LINE_TEXT), "let snake_case = 1;");
    assert_eq!(read(msg::GET_APP_DIRECTORY), "/opt/app");
    assert_eq!(read(msg::GET_PLUGIN_HOME_PATH), "/opt/app/plugins");
    assert_eq!(bench.host(msg::GET_CURRENT_COLUMN, 0, 0, "").value, 7);
    assert_eq!(bench.host(msg::GET_CURRENT_LINE, 0, 0, "").value, 0);
}

#[test]
fn host_buffer_messages() {
    let mut bench = Bench::new("x");
    bench.editor.add("/tmp/b.py", "y");
    let count = |bench: &mut Bench, which| bench.host(msg::GET_OPEN_FILE_COUNT, 0, which, "").value;
    assert_eq!(count(&mut bench, 0), 2);
    assert_eq!(count(&mut bench, 2), 0);
    let id = bench.host(msg::GET_BUFFER_ID_FROM_POSITION, 1, 0, "").value;
    assert_eq!(
        bench
            .host(msg::GET_POSITION_FROM_BUFFER_ID, id, 0, "")
            .value,
        1
    );
    assert_eq!(bench.host(msg::SWITCH_TO_FILE, 0, 0, "/tmp/b.py").value, 1);
    assert_eq!(bench.host(msg::GET_CURRENT_BUFFER_ID, 0, 0, "").value, id);
    let python = Language::from_name("python").unwrap();
    bench.host(msg::SET_CURRENT_LANGUAGE, 0, python.code(), "");
    assert_eq!(
        bench.host(msg::GET_CURRENT_LANGUAGE, 0, 0, "").range.0,
        python.code()
    );
    assert_eq!(bench.host(msg::GET_BUFFER_LANGUAGE, 99, 0, "").value, -1);
    assert_eq!(bench.host(msg::MENU_COMMAND, 0, 41006, "").value, 1);
    assert_eq!(bench.editor.commands, [HostCommand::Save]);
    let files = bench.host(msg::GET_SESSION_FILES, 0, 0, "a.session");
    assert_eq!(files.items.len(), 2);
}

#[test]
fn allocations_never_overlap() {
    let mut bench = Bench::new("");
    let first = bench.host(msg::ALLOCATE_MARKERS, 10, 0, "");
    assert_eq!((first.value, first.range.0), (1, 1));
    let second = bench.host(msg::ALLOCATE_MARKERS, 5, 0, "");
    assert_eq!((second.value, second.range.0), (1, 11));
    let third = bench.host(msg::ALLOCATE_MARKERS, 1, 0, "");
    assert_eq!((third.value, third.range.0), (0, 0));
    assert_eq!(bench.host(msg::ALLOCATE_INDICATORS, -3, 0, "").value, 0);
}

#[test]
fn unknown_messages_are_logged_once() {
    let mut bench = Bench::new("");
    assert_eq!(bench.sci(4999, 0, 0), 0);
    assert_eq!(bench.sci(4999, 0, 0), 0);
    assert_eq!(bench.adapter.unknown_messages(), [(Target::Main, 4999)]);
}
