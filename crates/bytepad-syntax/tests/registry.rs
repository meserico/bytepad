mod common;

use std::fs;

use bytepad_syntax::{
    LanguageDef, LanguageRegistry, Style, SymbolKind, SyntaxError, import_udl_xml,
};
use common::{depth, lex_user, lex_with};

#[test]
fn detection_uses_names_then_extensions_then_first_line() {
    let registry = LanguageRegistry::new();
    for (name, first_line, expected) in [
        ("/src/main.rs", "", "rust"),
        ("Makefile", "", "makefile"),
        ("CMakeLists.txt", "", "cmake"),
        ("notes.TXT", "", "text"),
        ("C:\\x\\Dockerfile.dev", "", "dockerfile"),
        (".env.local", "", "dotenv"),
        (".gitignore", "", "gitignore"),
        ("page.blade.php", "", "blade"),
        ("page.php", "", "php"),
        ("a.html.twig", "", "twig"),
        ("x.d.ts", "", "typescript"),
        ("a.m", "#import <Foundation/Foundation.h>", "objective-c"),
        ("a.m", "function y = f(x)", "matlab"),
        ("a.pl", "use strict;", "perl"),
        ("a.pl", ":- module(a, []).", "prolog"),
        ("a.v", "module top(", "verilog"),
        ("a.v", "module main", "v"),
        ("a.pp", "class foo::bar {", "puppet"),
        ("a.pp", "unit a;", "pascal"),
        ("run", "#!/usr/bin/env python3", "python"),
        ("run", "#!/bin/sh", "bash"),
        ("run", "#!/usr/bin/env node", "javascript"),
        ("run", "<?xml version=\"1.0\"?>", "xml"),
        ("run", "%!PS-Adobe-3.0", "postscript"),
    ] {
        assert_eq!(
            registry.detect(name, first_line).as_deref(),
            Some(expected),
            "{name} {first_line}"
        );
    }
    assert_eq!(registry.detect("README", "hello"), None);
    assert_eq!(registry.detect("", ""), None);
}

fn definition(source: &str) -> LanguageDef {
    LanguageDef::from_toml(source).unwrap()
}

#[test]
fn user_languages_extend_and_override() {
    let registry = LanguageRegistry::new();
    let mine = "id = 'mine'\nname = 'Mine'\nextends = 'c'\nextensions = 'rs mine'\nkeywords = [{ style = 'user1', words = 'zap int' }]";
    registry.add_user(definition(mine)).unwrap();
    let lines = lex_with(&registry, "mine", "zap int while /* c */");
    assert_eq!(lines[0].style_of("zap"), Style::User1);
    assert_eq!(lines[0].style_of("int"), Style::User1);
    assert_eq!(lines[0].style_of("while"), Style::Keyword);
    assert_eq!(lines[0].style_of("/*"), Style::Comment);
    assert_eq!(registry.detect("a.rs", "").as_deref(), Some("mine"));
    assert!(
        registry
            .ids()
            .iter()
            .any(|info| info.id == "mine" && info.user)
    );
    registry.remove_user("mine");
    assert!(registry.get("mine").is_none());
    assert_eq!(registry.detect("a.rs", "").as_deref(), Some("rust"));

    let own_c = "id = 'c'\nname = 'My C'\nextends = 'c'\nreplace = 'keywords'\nkeywords = [{ words = 'only' }]";
    registry.add_user(definition(own_c)).unwrap();
    let lines = lex_with(&registry, "c", "only while");
    assert_eq!(lines[0].style_of("only"), Style::Keyword);
    assert_eq!(lines[0].style_of("while"), Style::Default);
    assert_eq!(
        registry.ids().iter().filter(|info| info.id == "c").count(),
        1
    );
}

#[test]
fn invalid_definitions_are_reported() {
    let registry = LanguageRegistry::new();
    let add = |source: &str| registry.add_user(definition(source)).unwrap_err();
    assert!(matches!(add("name = 'x'"), SyntaxError::MissingId));
    assert!(matches!(
        add("id = 'x'\nextends = 'nowhere'"),
        SyntaxError::UnknownParent(_)
    ));
    let broken = add("id = 'x'\nrules = [{ pattern = 'ok' }, { pattern = '(' }]");
    assert!(matches!(broken, SyntaxError::Pattern { pattern, .. } if pattern == "("));
    assert!(LanguageDef::from_toml("id = 'x'\nunknown_key = 1").is_err());
    assert!(registry.get("x").is_none());
}

#[test]
fn user_directory_loads_in_any_order() {
    let directory = std::env::temp_dir().join(format!("bytepad-syntax-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    fs::write(
        directory.join("a.toml"),
        "id = 'child'\nname = 'Child'\nextends = 'parent'",
    )
    .unwrap();
    fs::write(
        directory.join("b.toml"),
        "id = 'parent'\nname = 'Parent'\nline_comments = ';'",
    )
    .unwrap();
    fs::write(directory.join("c.toml"), "id = ").unwrap();
    fs::write(directory.join("d.toml"), "id = 'd'\nextends = 'missing'").unwrap();
    let registry = LanguageRegistry::new();
    let failures = registry.load_user_dir(&directory);
    fs::remove_dir_all(&directory).unwrap();
    let failed: Vec<_> = failures
        .iter()
        .map(|(path, _)| path.file_name().unwrap())
        .collect();
    assert_eq!(failed, ["c.toml", "d.toml"]);
    let lines = lex_with(&registry, "child", "a ; b");
    assert_eq!(lines[0].style_of("; b"), Style::Comment);
    assert!(registry.load_user_dir(&directory).is_empty());
}

#[test]
fn registry_is_shared_between_threads() {
    let registry = LanguageRegistry::new();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| registry.get("rust").unwrap());
        }
    });
    let first = registry.get("rust").unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &first,
        &registry.get("rust").unwrap()
    ));
}

fn symbols(id: &str, source: &str) -> Vec<(String, SymbolKind, usize, Option<String>)> {
    let registry = LanguageRegistry::new();
    let found = registry.get(id).unwrap().symbols(&mut source.lines());
    found
        .into_iter()
        .map(|s| (s.name, s.kind, s.line, s.parent))
        .collect()
}

#[test]
fn symbols_have_kinds_lines_and_parents() {
    let entry = |name: &str, kind, line, parent: Option<&str>| {
        (name.to_owned(), kind, line, parent.map(str::to_owned))
    };
    assert_eq!(
        symbols(
            "python",
            "class A:\n    def b(self):\n        pass\ndef c(): pass\n# def d():"
        ),
        [
            entry("A", SymbolKind::Class, 0, None),
            entry("b", SymbolKind::Function, 1, Some("A")),
            entry("c", SymbolKind::Function, 3, None),
        ]
    );
    assert_eq!(
        symbols(
            "rust",
            "impl<T> Foo<T> {\n    pub fn new() {}\n}\n/*\nfn no() {}\n*/\nfn main() {}"
        ),
        [
            entry("Foo<T>", SymbolKind::Class, 0, None),
            entry("new", SymbolKind::Function, 1, Some("Foo<T>")),
            entry("main", SymbolKind::Function, 6, None),
        ]
    );
    assert_eq!(
        symbols("markdown", "# A\n## B\ntext\n# C"),
        [
            entry("A", SymbolKind::Heading, 0, None),
            entry("B", SymbolKind::Heading, 1, Some("A")),
            entry("C", SymbolKind::Heading, 3, None),
        ]
    );
    let names = |id: &str, source: &str| -> Vec<String> {
        symbols(id, source)
            .into_iter()
            .map(|symbol| symbol.0)
            .collect()
    };
    assert_eq!(
        names(
            "c",
            "int main(void) {\n  if (x) {\n  }\n}\nint proto(int);\nstruct s {"
        ),
        ["main", "s"]
    );
    assert_eq!(
        names(
            "java",
            "public class A {\n  private int b(String c) {\n    return d();"
        ),
        ["A", "b"]
    );
    assert_eq!(
        names(
            "javascript",
            "function a() {}\nconst b = (x) => x;\nclass C {\n  d() {\n    if (x) {"
        ),
        ["a", "b", "C", "d"]
    );
    assert_eq!(
        names(
            "php",
            "<?php\nfinal class A {\n  public static function b() {"
        ),
        ["A", "b"]
    );
    assert_eq!(names("ini", "[a]\nx=1\n[b]"), ["a", "b"]);
    assert_eq!(
        names(
            "sql",
            "CREATE TABLE IF NOT EXISTS t (\nCREATE OR REPLACE FUNCTION f()"
        ),
        ["t", "f"]
    );
}

#[test]
fn signatures_are_inherited_and_case_aware() {
    let registry = LanguageRegistry::new();
    assert!(registry.get("cpp").unwrap().signatures("printf")[0].contains("format"));
    assert!(
        !registry
            .get("_php")
            .unwrap()
            .signatures("StrLen")
            .is_empty()
    );
    assert!(
        registry
            .get("python")
            .unwrap()
            .signatures("nothing")
            .is_empty()
    );
    for (id, minimum) in [("c", 35), ("python", 35), ("_php", 45), ("javascript", 35)] {
        assert!(
            registry.get(id).unwrap().definition().signatures.len() >= minimum,
            "{id}"
        );
    }
}

const IMPORTED: &str = r#"<?xml version="1.0" encoding="UTF-8" ?>
<root>
  <UserLang name="My Script" ext="mys ms2" udlVersion="2.1">
    <Settings>
      <Global caseIgnored="yes" allowFoldOfComments="no" foldCompact="no" forcePureLC="0" decimalSeparator="0" />
      <Prefix Keywords1="no" Keywords2="yes" Keywords3="no" Keywords4="no" />
    </Settings>
    <KeywordLists>
      <Keywords name="Comments">00// 00# 01 02((EOL)) 03/* 03&lt;!-- 04*/ 04--&gt;</Keywords>
      <Keywords name="Numbers, prefix1">0x &amp;h</Keywords>
      <Keywords name="Operators1">+ - = &lt;</Keywords>
      <Keywords name="Folders in code1, open">{</Keywords>
      <Keywords name="Folders in code1, middle"></Keywords>
      <Keywords name="Folders in code1, close">}</Keywords>
      <Keywords name="Folders in code2, open">begin</Keywords>
      <Keywords name="Folders in code2, middle">else</Keywords>
      <Keywords name="Folders in code2, close">end</Keywords>
      <Keywords name="Folders in comment, open">region</Keywords>
      <Keywords name="Folders in comment, close">endregion</Keywords>
      <Keywords name="Keywords1">if then&#x000D;&#x000A;"end if"</Keywords>
      <Keywords name="Keywords2">str_</Keywords>
      <Keywords name="Delimiters">00" 01\ 02((" EOL)) 03[ 03( 04 05] 05) 06`` 07 08((EOL)) 09 10 11</Keywords>
    </KeywordLists>
    <Styles>
      <WordsStyle name="DEFAULT" fgColor="000000" bgColor="FFFFFF" fontStyle="0" nesting="0" />
    </Styles>
  </UserLang>
  <UserLang name="Old" ext="old">
    <Settings><Global caseIgnored="no" /><Prefix words1="no" /></Settings>
    <KeywordLists>
      <Keywords name="Delimiters">"'0"'0</Keywords>
      <Keywords name="Folder+">do</Keywords>
      <Keywords name="Folder-">done</Keywords>
      <Keywords name="Comment">1/* 2*/ 0//</Keywords>
      <Keywords name="Words1">let</Keywords>
    </KeywordLists>
  </UserLang>
</root>"#;

#[test]
fn imported_definitions_highlight_and_fold() {
    let mut imported = import_udl_xml(IMPORTED).unwrap();
    assert_eq!(imported.len(), 2);
    let old = imported.pop().unwrap();
    let mine = imported.pop().unwrap();
    assert_eq!(
        (mine.id.as_str(), mine.name.as_str()),
        ("my-script", "My Script")
    );
    assert_eq!(mine.extensions, ["mys", "ms2"]);
    assert_eq!(
        LanguageDef::from_toml(&mine.to_toml().unwrap()).unwrap(),
        mine
    );
    let lines = lex_user(
        mine,
        "IF x THEN str_abc &h1F // c\nend if # d\n\"a\\\"b\" + [x\ny] <!-- e\n--> ``to the end\nbegin {\n}\nelse\nend\n// region\n// endregion",
    );
    assert_eq!(lines[0].style_of("IF"), Style::Keyword);
    assert_eq!(lines[0].style_of("str_abc"), Style::Keyword2);
    assert_eq!(lines[0].style_of("&h1F"), Style::Number);
    assert_eq!(lines[0].style_of("// c"), Style::Comment);
    assert_eq!(lines[1].style_of("end if"), Style::Keyword);
    assert_eq!(lines[1].style_of("# d"), Style::Comment);
    assert_eq!(lines[2].style_of("a\\"), Style::String);
    assert_eq!(lines[2].style_of("+"), Style::Operator);
    assert_eq!(lines[3].style_of("y]"), Style::Character);
    assert_eq!(lines[3].style_of("<!-- e"), Style::Comment);
    assert_eq!(lines[4].style_of("the end"), Style::Preprocessor);
    assert_eq!(
        common::folds(&lines[5..]),
        [(2, 0), (-1, -1), (0, -1), (-1, -1), (1, 0), (-1, -1)]
    );

    let lines = lex_user(old, "let a = \"b\" 'c' /* d\n*/ do\ndone // e");
    assert_eq!(lines[0].style_of("let"), Style::Keyword);
    assert_eq!(lines[0].style_of("b\""), Style::String);
    assert_eq!(lines[0].style_of("c'"), Style::Character);
    assert_eq!(lines[1].style_of("*/"), Style::Comment);
    assert_eq!(lines[2].style_of("// e"), Style::Comment);
    assert_eq!(depth(&lines), 0);
}

#[test]
fn import_rejects_other_files() {
    assert!(matches!(
        import_udl_xml("<root/>"),
        Err(SyntaxError::NoLanguage)
    ));
    assert!(import_udl_xml("<root><UserLang name='x' <").is_err());
}

#[test]
fn documented_example_works() {
    let guide = include_str!("../../../docs/LANGUAGES.md");
    let example = guide
        .split("```toml\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let lines = lex_user(
        definition(example),
        "step mix { bake(1) } # c\nopt_x \"a ${2}\"\n@note text",
    );
    assert_eq!(lines[0].style_of("mix"), Style::Function);
    assert_eq!(lines[0].style_of("bake"), Style::Function);
    assert_eq!(lines[0].style_of("# c"), Style::Comment);
    assert_eq!(lines[1].style_of("opt_x"), Style::User1);
    assert_eq!(lines[1].style_of("2"), Style::Number);
    assert_eq!(lines[2].style_of("text"), Style::String);
}
