use bytepad_core::{
    document::{Document, DocumentId, LineChange, Pane},
    edit::{CommentAction, Deletion, Indent, Motion, MotionContext},
    encoding,
    lines::{LineOp, SortKey},
    selection::{Selection, Selections},
    text::Eol,
};

const P: Pane = Pane::Main;

fn doc(text: &str) -> Document {
    Document::from_bytes(DocumentId(1), "t", text.as_bytes(), Some(&encoding::UTF_8))
}

fn carets(d: &mut Document, ranges: &[(usize, usize)]) {
    let ranges = ranges.iter().map(|(a, h)| Selection::new(*a, *h)).collect();
    d.set_selections(P, Selections::from_ranges(ranges, 0));
}

fn heads(d: &Document) -> Vec<usize> {
    d.selections(P).iter().map(|s| s.head).collect()
}

#[test]
fn typing_is_one_undo_step() {
    let mut d = doc("");
    for c in ["a", "b", "c"] {
        d.insert(P, c);
    }
    assert!(d.is_modified());
    d.undo(P);
    assert_eq!(d.text(), "");
    assert!(!d.is_modified());
    d.redo(P);
    assert_eq!(d.text(), "abc");
}

#[test]
fn saving_splits_undo_runs() {
    let mut d = doc("");
    d.insert(P, "a");
    d.mark_saved();
    d.insert(P, "b");
    d.undo(P);
    assert_eq!(d.text(), "a");
    assert!(!d.is_modified());
}

#[test]
fn grouped_edits_undo_together() {
    let mut d = doc("x");
    d.begin_group();
    d.paste(P, "one");
    d.paste(P, "two");
    d.end_group();
    assert_eq!(d.text(), "onetwox");
    d.undo(P);
    assert_eq!(d.text(), "x");
}

#[test]
fn multiple_carets() {
    let mut d = doc("a\nb\nc");
    carets(&mut d, &[(1, 1), (3, 3), (5, 5)]);
    d.insert(P, ";");
    assert_eq!(d.text(), "a;\nb;\nc;");
    assert_eq!(heads(&d), [2, 5, 8]);
    d.delete(P, Deletion::Backward, "");
    assert_eq!(d.text(), "a\nb\nc");
    d.paste(P, "1\n2\n3");
    assert_eq!(d.text(), "a1\nb2\nc3");
}

#[test]
fn new_line_keeps_indent_and_splits_braces() {
    let mut d = doc("  fn {}");
    d.eol = Eol::Lf;
    d.set_caret(P, 6);
    d.new_line(P, true, Indent::default());
    assert_eq!(d.text(), "  fn {\n      \n  }");
    assert_eq!(heads(&d), [13]);
}

#[test]
fn pairs_surround_selection() {
    let mut d = doc("abc");
    d.select(P, 0, 3);
    d.type_pair(P, '(', ')');
    assert_eq!(d.text(), "(abc)");
    assert_eq!(d.selected_text(P), "abc");
}

#[test]
fn indentation_round_trip() {
    let mut d = doc("a\n\nb\nc");
    d.select(P, 0, 5);
    d.indent(P, Indent::default());
    assert_eq!(d.text(), "    a\n\n    b\nc");
    d.shift_lines(P, Indent::default(), false);
    assert_eq!(d.text(), "a\n\nb\nc");
}

#[test]
fn moves_and_duplicates_lines() {
    let mut d = doc("a\nb\nc");
    d.set_caret(P, 0);
    d.move_lines(P, true);
    assert_eq!(d.text(), "b\na\nc");
    d.move_lines(P, true);
    assert_eq!(d.text(), "b\nc\na");
    assert!(!d.move_lines(P, true));
    d.duplicate(P);
    assert_eq!(d.text(), "b\nc\na\na");
}

#[test]
fn deletes_lines_including_the_last() {
    let mut d = doc("a\nb\nc");
    d.set_caret(P, 5);
    d.delete_lines(P);
    assert_eq!(d.text(), "a\nb");
    d.set_caret(P, 0);
    d.delete_lines(P);
    assert_eq!(d.text(), "b");
    d.delete_lines(P);
    assert_eq!(d.text(), "");
}

#[test]
fn line_operations_keep_the_final_newline() {
    let mut d = doc("b\na\n");
    d.transform_lines(
        P,
        LineOp::Sort {
            key: SortKey::Lexicographic,
            descending: false,
        },
        4,
    );
    assert_eq!(d.text(), "a\nb\n");
}

#[test]
fn joins_and_splits() {
    let mut d = doc("one\n  two\nthree");
    d.select(P, 0, 13);
    d.join_lines(P);
    assert_eq!(d.text(), "one two three");
    d.split_lines(P, 7);
    assert_eq!(d.text(), "one two\nthree");
}

#[test]
fn comments_toggle() {
    let mut d = doc("  a\n    b\n");
    d.select(P, 0, 9);
    d.comment_lines(P, "//", CommentAction::Toggle);
    assert_eq!(d.text(), "  // a\n  //   b\n");
    d.comment_lines(P, "//", CommentAction::Toggle);
    assert_eq!(d.text(), "  a\n    b\n");
    d.select(P, 2, 3);
    d.comment_block(P, "/*", "*/", true);
    assert_eq!(d.text(), "  /*a*/\n    b\n");
    d.comment_block(P, "/*", "*/", false);
    assert_eq!(d.text(), "  a\n    b\n");
}

#[test]
fn column_editing() {
    let mut d = doc("abc\nd\nefg");
    d.select_columns(P, (0, 2), (2, 2), 4);
    assert_eq!(d.selections(P).len(), 3);
    d.column_insert(P, 4, |i| i.to_string());
    assert_eq!(d.text(), "ab0c\nd 1\nef2g");
}

#[test]
fn eol_conversion_keeps_carets() {
    let mut d = doc("ab\ncd\n");
    d.set_caret(P, 4);
    d.set_eol(P, Eol::Crlf);
    assert_eq!(d.text(), "ab\r\ncd\r\n");
    assert_eq!(heads(&d), [5]);
    d.undo(P);
    assert_eq!(d.text(), "ab\ncd\n");
}

#[test]
fn bookmarks_follow_text() {
    let mut d = doc("a\nb\nc");
    d.toggle_bookmark(1);
    d.set_caret(P, 0);
    d.paste(P, "x\ny\n");
    assert_eq!(d.bookmarked_lines().collect::<Vec<_>>(), [3]);
    d.invert_bookmarks();
    assert_eq!(d.bookmarked_lines().collect::<Vec<_>>(), [0, 1, 2, 4]);
}

#[test]
fn change_history_tracks_saves() {
    let mut d = doc("a\nb");
    d.set_caret(P, 3);
    d.insert(P, "!");
    assert_eq!(
        (d.line_change(0), d.line_change(1)),
        (None, Some(LineChange::Unsaved))
    );
    d.mark_saved();
    assert_eq!(d.line_change(1), Some(LineChange::Saved));
}

#[test]
fn second_view_follows_edits() {
    let mut d = doc("hello world");
    d.set_caret(Pane::Second, 6);
    d.paste(P, ">> ");
    assert_eq!(d.selections(Pane::Second).primary().head, 9);
}

#[test]
fn read_only_blocks_everything() {
    let mut d = doc("a");
    d.user_read_only = true;
    assert!(!d.insert(P, "x"));
    assert!(!d.delete_lines(P));
    assert_eq!(d.text(), "a");
}

#[test]
fn vertical_motion_and_extension() {
    let mut d = doc("abcd\nxy\nefgh");
    d.set_caret(P, 3);
    let context = |extend| MotionContext {
        extend,
        page: 10,
        tab_width: 4,
        word_chars: "",
    };
    d.move_carets(P, Motion::Down, &context(false));
    assert_eq!(heads(&d), [7]);
    d.move_carets(P, Motion::Down, &context(false));
    assert_eq!(heads(&d), [11]);
    d.move_carets(P, Motion::Up, &context(false));
    assert_eq!(heads(&d), [7]);
    d.move_carets(P, Motion::LineStart, &context(true));
    assert_eq!(d.selected_text(P), "xy");
    d.move_carets(P, Motion::DocumentEnd, &context(false));
    assert_eq!(heads(&d), [12]);
}

#[test]
fn random_edits_always_undo_cleanly() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for _ in 0..200 {
        let original = "alpha beta\r\n\tgamma {\n  δelta 🙂 }\n\nlast";
        let mut d = doc(original);
        for _ in 0..30 {
            let len = d.len() + 1;
            let ranges = [(next(len), next(len)), (next(len), next(len))];
            carets(&mut d, &ranges);
            match next(14) {
                0 => d.insert(P, "x"),
                1 => d.paste(P, "one\ntwo"),
                2 => d.delete(P, Deletion::Backward, ""),
                3 => d.delete(P, Deletion::WordForward, ""),
                4 => d.new_line(P, true, Indent::default()),
                5 => d.indent(P, Indent::default()),
                6 => d.shift_lines(P, Indent::default(), false),
                7 => d.move_lines(P, true),
                8 => d.move_lines(P, false),
                9 => d.duplicate(P),
                10 => d.delete_lines(P),
                11 => d.join_lines(P),
                12 => d.comment_lines(P, "#", CommentAction::Toggle),
                _ => d.transform_lines(P, LineOp::Reverse, 4),
            };
        }
        let last = d.text().into_owned();
        while d.undo(P) {}
        assert_eq!(d.text(), original);
        while d.redo(P) {}
        assert_eq!(d.text(), last);
    }
}
