use super::Bench;
use crate::app::Tone;
use bytepad_plugin::Value;
use std::fs;

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

fn clean(bench: &mut Bench) {
    assert_eq!(bench.errors(), Vec::<String>::new());
}

fn notices(bench: &mut Bench) -> Vec<String> {
    let toasts = &bench.app().toasts;
    toasts
        .iter()
        .filter(|t| t.tone != Tone::Error)
        .map(|t| t.text.clone())
        .collect()
}

fn selected(bench: &mut Bench) -> String {
    let pane = bench.app().focused;
    let open = bench.app().current().unwrap();
    let range = open.doc.selections(pane).iter().next().unwrap();
    let (from, to) = (range.anchor.min(range.head), range.anchor.max(range.head));
    open.doc.slice(from..to)
}

#[test]
fn align_code_automatic_and_dialog() {
    let mut bench = Bench::new(
        "align-code",
        &[("a.rs", "x\n\nlet a = 1;\r\nlet long = 2;\n\nk: 1\nkey: 2\n")],
    );
    bench.select(5, 5).run("auto");
    clean(&mut bench);
    assert_eq!(bench.text(), "x\n\nlet a    = 1;\r\nlet long = 2;\n\nk: 1\nkey: 2\n");
    let end = bench.text().chars().count();
    bench.select(end - 12, end).run("align");
    bench.submit(&[("symbol", Value::Selected(2)), ("padding", Value::Selected(1))]);
    assert!(bench.text().ends_with("k  : 1\nkey: 2\n"), "{}", bench.text());
    bench.select(0, 0).run("again");
    assert_eq!(bench.errors(), ["Align code: There is nothing to align here."]);
}

#[test]
fn multi_replace_panel() {
    let mut bench = Bench::new("multi-replace", &[("a.txt", "cat dog Cat\n")]);
    bench.run("panel").panel("find", text("cat")).panel("with", text("dog"));
    bench
        .panel("add", Value::Clicked)
        .panel("find", text("dog"))
        .panel("with", text("cat"));
    bench.panel("count", Value::Clicked);
    clean(&mut bench);
    assert!(bench.shown().contains("Matches: 3") && bench.shown().contains("cat  →  dog  (2)"));
    bench.panel("mark", Value::Clicked).panel("replace", Value::Clicked);
    assert_eq!(bench.text(), "dog cat dog\n");
    bench
        .panel("list_name", text("swap"))
        .panel("save", Value::Clicked)
        .panel("clear", Value::Clicked);
    bench.panel("replace", Value::Clicked);
    assert_eq!(bench.errors(), ["Multiple replace: The replacement list is empty."]);
    bench
        .panel("saved", Value::Selected(0))
        .panel("load", Value::Clicked)
        .panel("export", Value::Clicked);
    assert_eq!(bench.text(), "cat\tdog\ndog\tcat\n");
    bench.panel("clear", Value::Clicked).panel("import", Value::Clicked);
    assert!(bench.shown().contains("dog  →  cat"));
    bench.panel("regex", Value::Checked(true)).panel("find", text("(d)(o)"));
    bench
        .panel("with", text("$2$1"))
        .panel("priority", Value::Selected(1))
        .panel("scope", Value::Selected(2))
        .run("replace");
    assert_eq!(bench.text(), "cat\todg\nodg\tcat\n");
}

#[test]
fn line_filter_actions() {
    let mut bench = Bench::new("line-filter", &[("a.txt", "one\nTWO\nthree\ntwo")]);
    let action = |index| ("action", Value::Selected(index));
    bench.run("filter").submit(&[action(3), ("terms", text("two\nthree"))]);
    clean(&mut bench);
    assert!(bench.shown().contains("Lines: 3") && bench.shown().contains("2: TWO"));
    bench.panel("rows", Value::Selected(1));
    bench.run("filter").submit(&[action(4), ("terms", text("two"))]);
    assert_eq!(
        bench
            .app()
            .current()
            .unwrap()
            .doc
            .bookmarked_lines()
            .collect::<Vec<_>>(),
        [1, 3]
    );
    bench.run("filter").submit(&[action(1)]);
    assert_eq!(bench.text(), "one\nthree");
    bench
        .run("filter")
        .submit(&[action(0), ("terms", text("^o")), ("regex", Value::Checked(true))]);
    assert_eq!(bench.text(), "one");
    bench
        .run("filter")
        .submit(&[action(2), ("which", Value::Selected(1)), ("terms", text("zz"))]);
    assert_eq!(bench.text(), "one\n");
    clean(&mut bench);
}

#[test]
fn editorconfig_rules() {
    let rules = "root = true\n[*]\nindent_style = tab\nindent_size = 3\n[*.txt]\nend_of_line = crlf\n\
                 trim_trailing_whitespace = true\ninsert_final_newline = true\ncharset = utf-8-bom\n";
    let mut bench = Bench::new("editorconfig", &[(".editorconfig", rules), ("a.txt", "a  \nb")]);
    let id = bench.app().current().unwrap().doc.id();
    let indent = {
        let app = bench.app();
        app.docs[&id].indent(&app.settings)
    };
    assert_eq!((indent.width, indent.use_spaces), (3, false));
    bench.run("show");
    clean(&mut bench);
    assert!(bench.shown().contains("end_of_line") && bench.shown().contains("[*.txt]"));
    let path = bench.scratch.0.join("a.txt");
    bench.app().save(id);
    assert_eq!(fs::read(&path).unwrap(), b"\xEF\xBB\xBFa\r\nb\r\n");
    bench.run("sample");
    assert!(bench.text().contains("indent_style = tab\nindent_size = 3"));
    clean(&mut bench);
}

#[test]
fn color_tools_panel_and_conversion() {
    let mut bench = Bench::new("color-tools", &[("a.css", "a { color: red; top: #00ff0080 }\n")]);
    bench.select(12, 12).run("panel").settle();
    clean(&mut bench);
    assert!(bench.shown().contains("rgb(255, 0, 0)") && bench.shown().contains("With white: 3.99"));
    bench.panel("hsl", Value::Clicked);
    assert_eq!(bench.text(), "a { color: hsl(0, 100%, 50%); top: #00ff0080 }\n");
    bench.run("convert").submit(&[("format", Value::Selected(1))]);
    assert_eq!(
        bench.text(),
        "a { color: rgb(255, 0, 0); top: rgba(0, 255, 0, 0.502) }\n"
    );
    assert_eq!(notices(&mut bench), ["Colors converted: 2"]);
    bench.run("toggle").run("toggle");
    clean(&mut bench);
}

#[test]
fn html_tags_edit_pairs() {
    let mut bench = Bench::new("html-tags", &[("a.html", "<div>\n<b z a>é</b>\n</div>\n")]);
    bench.select(13, 13).run("rename");
    clean(&mut bench);
    bench.submit(&[("tag", text("em"))]);
    clean(&mut bench);
    assert_eq!(bench.text(), "<div>\n<em z a>é</em>\n</div>\n");
    bench.run("select-content");
    assert_eq!(selected(&mut bench), "é");
    bench.run("wrap").submit(&[("tag", text("i class=\"x\""))]);
    assert_eq!(bench.text(), "<div>\n<em z a><i class=\"x\">é</i></em>\n</div>\n");
    assert_eq!(selected(&mut bench), "é");
    bench.select(0, 0).run("matching").run("remove");
    assert_eq!(bench.text(), "<em z a><i class=\"x\">é</i></em>\n");
    bench.run("sort");
    assert_eq!(bench.text(), "<em a z><i class=\"x\">é</i></em>\n");
    bench.select(22, 22).run("close");
    assert!(
        bench.text().starts_with("<em a z><i class=\"x\">é</i></i></em>"),
        "{}",
        bench.text()
    );
    bench.select(0, 0).run("strip");
    assert_eq!(bench.text(), "é\n");
    clean(&mut bench);
}

#[test]
fn list_builder_both_ways() {
    let mut bench = Bench::new("list-builder", &[("a.txt", "b\nO'x\n\nb\n7\n")]);
    bench.run("build").submit(&[("unique", Value::Checked(true))]);
    clean(&mut bench);
    assert_eq!(bench.text(), "IN ('b', 'O''x', 7)\n");
    bench.run("split");
    assert_eq!(bench.text(), "b\nO'x\n7\n");
    bench.run("again");
    assert_eq!(bench.text(), "IN ('b', 'O''x', 7)\n");
}

#[test]
fn surround_and_split() {
    let mut bench = Bench::new("surround", &[("a.rs", "  f(a, g(b, c));\n")]);
    bench.select(9, 10).run("wrap").submit(&[("pair", Value::Selected(4))]);
    clean(&mut bench);
    assert_eq!(bench.text(), "  f(a, g(\"b\", c));\n");
    assert_eq!(selected(&mut bench), "b");
    bench.run("change");
    clean(&mut bench);
    bench.submit(&[("pair", Value::Selected(1))]);
    assert_eq!(bench.text(), "  f(a, g([b], c));\n");
    bench.run("remove").run("select-inside");
    assert_eq!(selected(&mut bench), "b, c");
    bench.run("select-inside");
    assert_eq!(selected(&mut bench), "a, g(b, c)");
    bench.select(4, 4).run("split-comma");
    assert_eq!(bench.text(), "  f(\n      a,\n      g(b, c),\n  );\n");
    bench.select(6, 6).run("join");
    assert_eq!(bench.text(), "  f(a, g(b, c));\n");
    clean(&mut bench);
}

#[test]
fn comment_boxes_life() {
    let mut bench = Bench::new("comment-boxes", &[("a.rs", "  // Hello\nfn a() {}\n")]);
    bench
        .run("draw")
        .submit(&[("width", text("0")), ("style", Value::Selected(1))]);
    clean(&mut bench);
    assert_eq!(
        bench.text(),
        "  // ┌───────┐\n  // │ Hello │\n  // └───────┘\nfn a() {}\n"
    );
    bench.select(23, 23).app().edit(|doc, pane| doc.paste(pane, "Oh, "));
    bench.run("update");
    assert!(
        bench.text().starts_with("  // ┌───────────┐\n  // │ "),
        "{}",
        bench.text()
    );
    assert_eq!(bench.text().lines().map(|line| line.chars().count()).max(), Some(18));
    bench.run("remove").run("separator").submit(&[("column", text("12"))]);
    assert!(bench.text().starts_with("  // -------\n  // "), "{}", bench.text());
    let long = bench.text().chars().count();
    bench
        .select(long, long)
        .app()
        .edit(|doc, pane| doc.paste(pane, "// one two three"));
    bench.run("wrap").submit(&[("column", text("13"))]);
    assert!(bench.text().ends_with("// one two\n// three"), "{}", bench.text());
    clean(&mut bench);
}
