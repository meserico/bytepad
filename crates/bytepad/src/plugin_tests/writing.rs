use super::Bench;
use crate::settings::Step;
use bytepad_core::selection::{Selection, Selections};
use bytepad_plugin::Value;
use eframe::egui;

fn text(value: &str) -> Value {
    Value::Text(value.into())
}

fn no_errors(bench: &mut Bench) {
    assert_eq!(bench.errors(), Vec::<String>::new());
}

fn type_text(bench: &mut Bench, typed: &str) {
    bench.app().edit(|doc, pane| doc.paste(pane, typed));
    bench.settle();
}

#[test]
fn snippets_expand_and_follow_placeholders() {
    let mut bench = Bench::new("snippets", &[("a.c", "{\r\n\tfor\r\n}\r\n")]);
    bench.select(7, 7).run("expand");
    assert_eq!(
        bench.text(),
        "{\r\n\tfor (int i = 0; i < count; i++) {\r\n\t    \r\n\t}\r\n}\r\n"
    );
    bench.run("next");
    type_text(&mut bench, "index");
    bench.run("next");
    type_text(&mut bench, "10");
    bench.run("next");
    type_text(&mut bench, "run(index);");
    no_errors(&mut bench);
    assert_eq!(
        bench.text(),
        "{\r\n\tfor (int index = 0; index < 10; index++) {\r\n\t    run(index);\r\n\t}\r\n}\r\n"
    );
    bench.run("next");
    assert_eq!(bench.errors().len(), 1);
}

#[test]
fn the_tab_key_expands_and_moves_then_indents_again() {
    let mut bench = Bench::new("snippets", &[("a.c", "for")]);
    let tab = |bench: &mut Bench, back| {
        let ctx = bench.harness.ctx.clone();
        bench.app().perform(&ctx, Step::Tab { back });
        bench.harness.run_steps(1);
    };
    bench.select(3, 3);
    tab(&mut bench, false);
    assert!(bench.text().starts_with("for (int i"), "{}", bench.text());
    tab(&mut bench, false);
    type_text(&mut bench, "9");
    tab(&mut bench, false);
    type_text(&mut bench, "x");
    assert!(bench.text().contains("(int 9 = 0; 9 < x; 9++)"), "{}", bench.text());
    let before = bench.text();
    tab(&mut bench, false);
    tab(&mut bench, false);
    assert_ne!(bench.text(), before);
    no_errors(&mut bench);
}

#[test]
fn snippets_panel_adds_and_inserts() {
    let mut bench = Bench::new("snippets", &[("a.rs", "")]);
    bench.run("panel").run("add");
    bench.submit(&[("trigger", text("hi")), ("body", text("hello ${1:you}"))]);
    assert!(bench.shown().contains("hi   hello ${1:you}"));
    bench.panel("query", text("hello")).panel("insert", Value::Clicked);
    assert_eq!(bench.text(), "hello you");
    bench.panel("delete", Value::Clicked).submit(&[]);
    assert!(!bench.shown().contains("hi   hello"));
    no_errors(&mut bench);
}

#[test]
fn abbreviations_expand_and_wrap() {
    let mut bench = Bench::new("abbreviations", &[("a.html", "<body>\r\n  ul>li.x*2\r\n</body>\r\n")]);
    bench.select(19, 19).run("expand");
    assert_eq!(
        bench.text(),
        "<body>\r\n  <ul>\r\n      <li class=\"x\"></li>\r\n      <li class=\"x\"></li>\r\n  </ul>\r\n</body>\r\n"
    );
    type_text(&mut bench, "a");
    assert!(
        bench
            .text()
            .contains("<li class=\"x\">a</li>\r\n      <li class=\"x\"></li>")
    );
    bench.run("wrap").submit(&[("abbreviation", text("em"))]);
    assert!(bench.text().contains("\r\n      <em><li class=\"x\">a</li></em>\r\n"));
    no_errors(&mut bench);

    let mut bench = Bench::new("abbreviations", &[("a.css", "a { p10-20+bgc }")]);
    bench.select(14, 14).run("expand");
    assert_eq!(bench.text(), "a { padding: 10px 20px;\nbackground-color: ; }");
    type_text(&mut bench, "red");
    assert!(bench.text().contains("background-color: red;"));
    bench.run("expand");
    assert_eq!(bench.errors().len(), 1);
}

#[test]
fn markdown_contents_tables_and_styles() {
    let source = "# T\r\n\r\n## Città\r\n\r\na|b\r\n-|-\r\n1|22222\r\n\r\n1. x\r\n1. y\r\n";
    let mut bench = Bench::new("markdown-tools", &[("a.md", source)]);
    bench.run("format-tables").run("renumber");
    assert!(
        bench
            .text()
            .contains("| a   | b     |\r\n| --- | ----- |\r\n| 1   | 22222 |\r\n")
    );
    assert!(bench.text().contains("1. x\r\n2. y"));
    bench.select(5, 5).run("toc").submit(&[]);
    assert!(
        bench
            .text()
            .starts_with("# T\r\n\r\n<!-- toc 2-4 -->\r\n\r\n- [Città](#città)\r\n\r\n<!-- /toc -->\r\n")
    );
    no_errors(&mut bench);

    let mut bench = Bench::new("markdown-tools", &[("b.md", "one\nè due\n")]);
    bench.select(0, 9).run("bold");
    assert_eq!(bench.text(), "**one**\n**è due**\n");
    bench.run("bold");
    assert_eq!(bench.text(), "one\nè due\n");
    bench.select(0, 0).run("heading-down").run("heading-down").run("task");
    assert_eq!(bench.text(), "- [ ] ## one\nè due\n");
    bench.run("insert-table").submit(&[("columns", text("0"))]);
    assert_eq!(bench.errors().len(), 1);
}

#[test]
fn generators_insert_one_value_per_caret() {
    let mut bench = Bench::new("generators", &[("a.txt", "a\nb\n")]);
    let carets = vec![Selection::new(0, 1), Selection::new(2, 3)];
    let place = |bench: &mut Bench| {
        let carets = carets.clone();
        let app = bench.app();
        app.edit(|doc, pane| doc.set_selections(pane, Selections::from_ranges(carets, 0)));
    };
    place(&mut bench);
    bench.run("uuid7");
    let made = bench.text();
    let ids: Vec<&str> = made.lines().collect();
    assert!(ids.len() == 2 && ids[0].len() == 36 && ids[0] < ids[1], "{ids:?}");
    bench
        .run("password")
        .submit(&[("length", text("12")), ("symbols", Value::Checked(false))]);
    let made = bench.text();
    let words: Vec<&str> = made.lines().collect();
    assert!(
        words.iter().all(|word| word.len() == 12) && words[0] != words[1],
        "{words:?}"
    );
    bench.run("number").submit(&[("low", text("5")), ("high", text("5"))]);
    assert_eq!(bench.text(), "5\n5\n");
    bench
        .run("date")
        .submit(&[("pattern", text("[at] YYYY"))])
        .run("date-again");
    assert!(bench.text().starts_with("at 20"));
    bench
        .run("text")
        .submit(&[("unit", Value::Selected(1)), ("count", text("2"))]);
    assert_eq!(bench.text().matches('.').count(), 4);
    no_errors(&mut bench);
    bench.run("text").submit(&[("count", text("0"))]);
    assert_eq!(bench.errors().len(), 1);
}

#[test]
fn converter_converts_selection_and_panel() {
    let mut bench = Bench::new("converter", &[("a.txt", "é 1709210096")]);
    bench.select(0, 1).run("text-hex");
    assert_eq!(bench.text(), "C3 A9 1709210096");
    bench.run("hex-text").select(2, 12).run("unix-date");
    assert!(bench.text().starts_with("é 2024-02-29T"));
    bench.run("unix-date");
    assert_eq!(bench.text(), "é 1709210096");
    bench.run("panel").panel("input", text("-255"));
    assert!(bench.shown().contains("-0xFF") && bench.shown().contains("0xFF01"));
    bench.panel("results", Value::Selected(1));
    assert_eq!(bench.text(), "é -0xFF");
    no_errors(&mut bench);
}

#[test]
fn string_escape_remembers_the_format() {
    let mut bench = Bench::new("string-escape", &[("a.txt", "a\"\n")]);
    bench
        .run("escape")
        .submit(&[("format", Value::Selected(1)), ("quotes", Value::Checked(true))]);
    assert_eq!(bench.text(), "\"a\\\"\\n\"");
    bench.run("again-unescape");
    assert_eq!(bench.text(), "a\"\n");
    bench.run("again-escape");
    assert_eq!(bench.text(), "\"a\\\"\\n\"");
    no_errors(&mut bench);
}

#[test]
fn calculator_replaces_appends_and_follows() {
    let mut bench = Bench::new("calculator", &[("a.txt", "x = 0.1 + 0.2\r\nx * 10\r\nè 2+3 qui\r\n")]);
    bench.select(15, 15).run("append").run("append");
    assert!(bench.text().contains("\r\nx * 10 = 3\r\n"));
    let at = bench.text().chars().position(|c| c == 'è').unwrap();
    bench.select(at + 2, at + 5).run("replace");
    assert!(bench.text().contains("è 5 qui"));
    bench.select(0, 0).run("panel");
    assert!(bench.shown().contains("= 0.3"));
    type_text(&mut bench, "y = 7 * 6\n");
    bench.select(0, 0).settle();
    assert!(bench.shown().contains("= 42"), "{}", bench.shown());
    no_errors(&mut bench);
    bench.select(0, 1).run("replace");
    assert_eq!(bench.errors().len(), 1);
}

#[test]
fn notes_are_kept() {
    let mut bench = Bench::new("notes", &[("a.txt", "keep me\r\nend")]);
    bench.select(0, 7).run("save-selection").run("panel");
    assert!(bench.shown().contains("keep me"));
    bench.panel("text", text("changed\n")).panel("new", Value::Clicked);
    bench.submit(&[("name", text("Second"))]).panel("text", text("two"));
    bench.panel("note", Value::Selected(0));
    bench.app().load_plugins();
    bench.select(0, 7).run("insert").run("panel");
    assert_eq!(bench.text(), "changed\r\n\r\nend");
    assert!(bench.shown().contains("Second"));
    bench.panel("delete", Value::Clicked).submit(&[]);
    assert!(!bench.shown().contains("keep me"));
    no_errors(&mut bench);
}

#[test]
fn a_dialog_takes_what_is_typed_right_away() {
    let mut bench = Bench::new("notes", &[("a.txt", "text")]);
    bench.run("panel").run("new").settle();
    bench.harness.event(egui::Event::Text("Shopping".into()));
    bench.harness.run_steps(2);
    bench.harness.key_press(egui::Key::Enter);
    bench.harness.run_steps(3);
    assert!(bench.app().dialogs.plugin.is_none());
    assert!(bench.shown().contains("Shopping"));
    assert_eq!(bench.text(), "text");
    no_errors(&mut bench);
}

#[test]
fn a_dialog_replaces_the_proposed_text_when_typing() {
    let mut bench = Bench::new("html-tags", &[("a.html", "<div>x</div>")]);
    bench.select(2, 2).run("rename").settle();
    bench.harness.event(egui::Event::Text("main".into()));
    bench.harness.run_steps(2);
    bench.harness.key_press(egui::Key::Enter);
    bench.harness.run_steps(3);
    assert_eq!(bench.text(), "<main>x</main>");
    no_errors(&mut bench);
}

#[test]
fn number_tools_measure_change_and_insert() {
    let mut bench = Bench::new("number-tools", &[("a.txt", "a 1.5\r\nb 2\r\nc -1\r\n")]);
    bench.run("statistics").panel("format", Value::Selected(0));
    assert!(bench.shown().contains("Code(\"2.5\")") && bench.shown().contains("Code(\"0.8333333333\")"));
    bench.select(0, 12).settle();
    assert!(bench.shown().contains("Code(\"3.5\")"));
    bench.run("change").submit(&[("step", text("0.5"))]);
    assert_eq!(bench.text(), "a 2.0\r\nb 2.5\r\nc -1\r\n");
    bench
        .select(0, 14)
        .run("sequence")
        .submit(&[("start", text("9")), ("width", text("2"))]);
    assert_eq!(bench.text(), "09a 2.0\r\n10b 2.5\r\nc -1\r\n");
    bench
        .select(0, 0)
        .run("separators")
        .submit(&[("target", Value::Selected(1))]);
    assert_eq!(bench.text(), "09a 2,0\r\n10b 2,5\r\nc -1\r\n");
    no_errors(&mut bench);
    bench.run("round").submit(&[("places", text("x"))]);
    assert_eq!(bench.errors().len(), 1);
}
