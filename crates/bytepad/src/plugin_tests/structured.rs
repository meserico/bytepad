use super::Bench;
use bytepad_plugin::Value;
use std::path::Path;

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

fn selected(bench: &mut Bench) -> String {
    let pane = bench.app().focused;
    let open = bench.app().current().unwrap();
    let range = open
        .doc
        .selections(pane)
        .iter()
        .next()
        .map(|s| (s.anchor.min(s.head), s.anchor.max(s.head)));
    let (start, end) = range.unwrap();
    open.doc.slice(start..end)
}

fn decorated(bench: &mut Bench) -> usize {
    let open = bench.app().current().unwrap();
    open.decorations().map(|d| d.lines.len()).sum()
}

fn is_clean(bench: &mut Bench) {
    assert_eq!(bench.errors(), Vec::<String>::new());
}

#[test]
fn xml_tools_format_check_and_search() {
    let source = "<a><b x=\"1\">è</b><!-- c --><b x=\"2\"/></a>\n";
    let mut bench = Bench::new("xml-tools", &[("a.xml", source)]);
    bench.run("format");
    let pretty = "<a>\n    <b x=\"1\">è</b>\n    <!-- c -->\n    <b x=\"2\"/>\n</a>\n";
    assert_eq!(bench.text(), pretty);
    bench
        .run("check")
        .run("search")
        .submit(&[("expression", text("//b[@x='2']"))]);
    assert!(bench.shown().contains("4: <b x=\\\"2\\\"/>"), "{}", bench.shown());
    bench.panel("results", Value::Selected(0));
    assert_eq!(selected(&mut bench), "<b x=\"2\"/>");
    bench.settle();
    assert_eq!(bench.app().plugins.status.values().next().unwrap(), "/a/b[2]");
    bench.select(0, 0).run("minify");
    assert_eq!(bench.text(), source);
    is_clean(&mut bench);
    bench.run("search").submit(&[("expression", text("//b[position()>1]"))]);
    assert!(bench.errors()[0].contains("position()>1"), "{:?}", bench.errors());
}

#[test]
fn xml_tools_mark_the_wrong_line() {
    let mut bench = Bench::new("xml-tools", &[("a.xml", "<a>\n  <b>\n</a>")]);
    bench.run("check");
    assert_eq!(
        bench.errors(),
        ["XML tools: Line 3, column 1: Expected </b>, found </a>."]
    );
    assert_eq!(decorated(&mut bench), 1);
    bench.run("format");
    assert_eq!(bench.text(), "<a>\n  <b>\n</a>");
}

#[test]
fn json_viewer_shows_filters_and_selects() {
    let source = "{\"list\": [1, {\"name\": \"è\"},], // x\n \"end\": null}";
    let mut bench = Bench::new("json-viewer", &[("a.json", source)]);
    bench.run("panel");
    assert!(bench.shown().contains("Values: 6"), "{}", bench.shown());
    bench.panel("filter", text("NAME"));
    assert!(!bench.shown().contains("\"end\""));
    bench.panel("tree", Value::Selected(3));
    assert_eq!(selected(&mut bench), "\"è\"");
    assert!(bench.shown().contains("$.list[1].name"));
    bench.run("panel");
    assert!(bench.app().plugins.panels.is_empty());
    is_clean(&mut bench);
    let caret = source.find("null").unwrap();
    bench.select(caret, caret).run("path");
    assert!(bench.shown().contains("$.end"), "{}", bench.shown());
}

#[test]
fn json_viewer_explains_errors() {
    let mut bench = Bench::new("json-viewer", &[("a.json", "{\"a\": 1,\n \"b\" 2}")]);
    bench.run("panel");
    assert!(
        bench.shown().contains("Line 2, column 6: A colon is missing."),
        "{}",
        bench.shown()
    );
    bench.panel("go", Value::Clicked);
    is_clean(&mut bench);
}

#[test]
fn csv_tools_edit_columns_and_rows() {
    let source = "id;name\n10;è\n9;\"b;c\"\n";
    let mut bench = Bench::new("csv-tools", &[("a.csv", source)]);
    bench.run("panel");
    assert!(
        bench.shown().contains("Rows: 2, columns: 2, delimiter: Semicolon"),
        "{}",
        bench.shown()
    );
    bench.panel("rows", Value::Selected(1));
    assert_eq!(selected(&mut bench), "9;\"b;c\"");
    bench.select(0, 0).run("align");
    assert_eq!(bench.text(), "id;name\n10;è\n9 ;\"b;c\"\n");
    bench.run("unalign");
    assert_eq!(bench.text(), source);
    bench.run("sort").submit(&[("column", Value::Selected(0))]);
    assert_eq!(bench.text(), "id;name\n9;\"b;c\"\n10;è\n");
    bench.run("columns").submit(&[
        ("c0", Value::Checked(false)),
        ("c1", Value::Checked(true)),
        ("action", Value::Selected(2)),
    ]);
    assert_eq!(bench.text(), "id\n9\n10\n");
    is_clean(&mut bench);
}

#[test]
fn csv_tools_check_and_convert() {
    let mut bench = Bench::new("csv-tools", &[("my list.csv", "id,name\n1,x|y\n2\n3,z\n")]);
    bench.run("check");
    assert!(
        bench.shown().contains("Line 3: 1 columns instead of 2"),
        "{}",
        bench.shown()
    );
    assert_eq!(decorated(&mut bench), 1);
    bench.panel("problems", Value::Selected(0));
    assert_eq!(selected(&mut bench), "2");
    bench.run("delimiter").submit(&[("new_delimiter", Value::Selected(3))]);
    assert_eq!(bench.text(), "id|name\n1|\"x|y\"\n2\n3|z\n");
    bench.run("convert").submit(&[("format", Value::Selected(2))]);
    assert!(
        bench
            .text()
            .starts_with("INSERT INTO my_list (id, name) VALUES (1, 'x|y');\n"),
        "{}",
        bench.text()
    );
    assert_eq!(bench.app().current().unwrap().doc.language, "sql");
    is_clean(&mut bench);
}

#[test]
fn sql_formatter_uses_the_saved_options() {
    let mut bench = Bench::new(
        "sql-formatter",
        &[("a.sql", "select a,b from t where c='è' and d=1;\n")],
    );
    bench.run("options").submit(&[("indent", Value::Selected(1))]);
    bench.run("format");
    assert_eq!(bench.text(), "SELECT\n  a,\n  b\nFROM t\nWHERE c = 'è'\n  AND d = 1;\n");
    bench.run("minify");
    assert_eq!(bench.text(), "SELECT a, b FROM t WHERE c = 'è' AND d = 1;\n");
    is_clean(&mut bench);
}

#[test]
fn data_converter_opens_the_result() {
    let mut bench = Bench::new("data-converter", &[("a.yaml", "z: 1\na:\n  - {k: è}\n")]);
    bench.run("convert").submit(&[("target", Value::Selected(2))]);
    assert_eq!(bench.text(), "z = 1\n\n[[a]]\nk = \"è\"\n");
    assert_eq!(bench.app().current().unwrap().doc.language, "toml");
    bench.run("convert").submit(&[("target", Value::Selected(0))]);
    assert_eq!(
        bench.text(),
        "{\n    \"z\": 1,\n    \"a\": [\n        {\n            \"k\": \"è\"\n        }\n    ]\n}\n"
    );
    is_clean(&mut bench);
    bench
        .run("convert")
        .submit(&[("source", Value::Selected(2)), ("target", Value::Selected(1))]);
    assert_eq!(
        bench.errors(),
        ["Data converter: This is not valid TOML: error at line 1, column 1."]
    );
}

#[test]
fn todo_list_follows_all_documents() {
    let files = [("a.rs", "// TODO: one\nlet TODO = 1;\n"), ("b.py", "x\n# FIXME è\n")];
    let mut bench = Bench::new("todo-list", &files);
    bench.run("panel");
    let shown = bench.shown();
    assert!(
        shown.contains("All (2)") && shown.contains("TODO: one") && shown.contains("FIXME è"),
        "{shown}"
    );
    bench.panel("tasks", Value::Selected(3));
    assert_eq!(selected(&mut bench), "FIXME è");
    bench.panel("tasks", Value::Selected(1));
    assert_eq!(selected(&mut bench), "TODO: one");
    bench.panel("show", Value::Selected(2));
    assert!(!bench.shown().contains("TODO: one"));
    bench.panel("tags", text("TODO, one"));
    assert!(bench.shown().contains("All (1)"), "{}", bench.shown());
    bench.app().edit(|doc, pane| doc.paste(pane, "done"));
    bench.settle();
    assert!(bench.shown().contains("No tasks found."), "{}", bench.shown());
    is_clean(&mut bench);
}

#[test]
fn log_viewer_colors_counts_and_extracts() {
    let source = "INFO start\nERROR one\n  at x\nWARN two\nplain\nerror: three\n";
    let mut bench = Bench::new("log-viewer", &[("a.log", source)]);
    bench.settle();
    assert_eq!(decorated(&mut bench), 5);
    bench.run("panel");
    assert!(bench.shown().contains("Errors (2)"), "{}", bench.shown());
    bench.select(0, 0).run("next-error");
    assert_eq!(selected(&mut bench), "ERROR one");
    bench.run("next-error");
    assert_eq!(selected(&mut bench), "error: three");
    bench.run("previous-error");
    assert_eq!(selected(&mut bench), "ERROR one");
    bench.app().edit(|doc, pane| doc.paste(pane, "nothing"));
    bench.settle();
    assert_eq!(decorated(&mut bench), 3);
    assert!(bench.shown().contains("Errors (1)"), "{}", bench.shown());
    bench
        .run("extract")
        .submit(&[("level", Value::Selected(0)), ("contains", text("T"))]);
    assert_eq!(bench.text(), "INFO start\nnothing\n  at x\nWARN two\nerror: three\n");
    is_clean(&mut bench);
}

#[test]
fn duplicate_lines_show_and_reduce() {
    let mut bench = Bench::new("duplicate-lines", &[("a.txt", "b\na\nB\nb\nè\n")]);
    bench.run("panel");
    assert_eq!(decorated(&mut bench), 2);
    bench.panel("ignore_case", Value::Checked(true));
    assert_eq!(decorated(&mut bench), 3);
    bench
        .panel("groups", Value::Selected(0))
        .panel("groups", Value::Selected(0));
    assert_eq!(selected(&mut bench), "B");
    bench.select(0, 0).run("count");
    assert_eq!(bench.text(), "3\tb\n1\ta\n1\tè\n");
    let first = bench.app().panes[0].tabs[0];
    bench.app().activate_document(first);
    bench.run("keep-unique");
    assert_eq!(bench.text(), "a\nè\n");
    is_clean(&mut bench);
}

#[test]
fn linked_files_jump_between_pairs() {
    let mut bench = Bench::new("linked-files", &[("a.cpp", "source"), ("other.txt", "")]);
    let folder = bench.scratch.0.clone();
    bench.run("jump");
    assert_eq!(bench.errors(), ["Linked files: No linked files found."]);
    let show = |bench: &mut Bench, path: &Path| {
        bench.app().open_path(path);
        bench.harness.run_steps(2);
    };
    let header = bench.scratch.file("a.h", "header");
    show(&mut bench, &folder.join("a.cpp"));
    bench.run("jump");
    assert_eq!(bench.text(), "header");
    bench.run("jump");
    assert_eq!(bench.text(), "source");
    std::fs::create_dir(folder.join("tests")).unwrap();
    std::fs::write(folder.join("tests/a_test.cpp"), "test").unwrap();
    show(&mut bench, &header);
    bench.run("jump").submit(&[("file", Value::Selected(1))]);
    assert_eq!(bench.text(), "test");
}

#[test]
fn large_documents_stay_within_the_budget() {
    let grow = |head: &str, row: &str, tail: &str, size: usize| format!("{head}{}{tail}", row.repeat(size / row.len()));
    let xml = grow("<a>", "<b x=\"1\" yy='2'><c>text</c></b>\n", "</a>", 1 << 20);
    let json = grow("[", "{\"key\": \"value\", \"n\": [1, 2.5, null]},\n", "0]", 2 << 20);
    let csv = grow("id,name,x\n", "12,some \"name\",\"a, b\"\n", "", 2 << 20);
    let sql = grow("", "select a, b from t where c = 1 and d in (1, 2);\n", "", 1 << 19);
    let yaml = grow("", "- key: value\n  list: [1, 2.5, x]\n", "", 1 << 19);
    let log = grow(
        "",
        "2024-01-02 03:04:05 ERROR some.module: it went wrong\n",
        "",
        4 << 20,
    );
    let lines = grow("", "one line\nanother line here\n", "", 2 << 20);
    let code = grow("", "let a = TOTAL; // TODO: b\n", "", 2 << 20);
    for (plugin, name, source, commands) in [
        ("xml-tools", "a.xml", &xml, &["check", "format", "minify"][..]),
        ("json-viewer", "a.json", &json, &["panel", "path"]),
        ("csv-tools", "a.csv", &csv, &["panel", "check", "align", "unalign"]),
        ("sql-formatter", "a.sql", &sql, &["format", "minify"]),
        ("data-converter", "a.yaml", &yaml, &["convert"]),
        ("log-viewer", "a.log", &log, &["panel", "next-error"]),
        ("duplicate-lines", "a.txt", &lines, &["panel", "keep-unique"]),
        ("todo-list", "a.rs", &code, &["panel"]),
    ] {
        let mut bench = Bench::new(plugin, &[(name, source)]);
        for command in commands {
            let start = std::time::Instant::now();
            bench.run(command);
            if *command == "convert" {
                bench.submit(&[("target", Value::Selected(0))]);
            }
            eprintln!("{plugin} {command} {:?}", start.elapsed());
            assert_eq!(bench.errors(), Vec::<String>::new(), "{plugin} {command}");
        }
    }
}
