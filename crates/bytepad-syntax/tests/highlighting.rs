mod common;

use bytepad_syntax::Style::{self, *};
use common::{lex, lex_user};

fn check(id: &str, source: &str, expected: &[(usize, &str, Style)]) {
    let lines = lex(id, source);
    let wrong: Vec<_> = expected
        .iter()
        .filter(|(line, fragment, style)| lines[*line].style_of(fragment) != *style)
        .map(|(line, fragment, style)| {
            format!(
                "{id}:{line} `{fragment}` is {:?}, not {style:?}",
                lines[*line].style_of(fragment)
            )
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn c_family() {
    check(
        "c",
        "#include <stdio.h>\n/* a\n b */ int main(void) { return 0x1Fu; } // end\nprintf(\"%d\\n\", x);\nchar c = '\\'';\n#define MAX 3\n/**/ int y;",
        &[
            (0, "#include", Preprocessor),
            (0, "<stdio.h>", String),
            (1, "a", Comment),
            (2, "b", Comment),
            (2, "int", Type),
            (2, "main", Function),
            (2, "return", Keyword),
            (2, "0x1Fu", Number),
            (2, "// end", Comment),
            (3, "printf", Builtin),
            (3, "%d", Escape),
            (3, "\\n", Escape),
            (4, "'", Character),
            (4, "\\'", Escape),
            (4, ";", Operator),
            (5, "MAX", Constant),
            (6, "int", Type),
        ],
    );
    check(
        "cpp",
        "auto s = R\"x(a\n)\" b)x\"; class Foo : public Bar {};\nstd::vector<int> v = 1'000;",
        &[
            (0, "auto", Keyword),
            (0, "R\"x(", String),
            (1, "b)", String),
            (1, "class", Keyword),
            (1, "Foo", Type),
            (2, "vector", Type),
            (2, "1'000", Number),
        ],
    );
    check(
        "csharp",
        "var s = $\"a{b + 1}c\"; // x\nstring p = @\"C:\\\"; int q;\npublic class Foo { }",
        &[
            (0, "a{", String),
            (0, "b +", Default),
            (0, "1", Number),
            (0, "c\"", String),
            (0, "// x", Comment),
            (1, "C:", String),
            (1, "int", Type),
            (2, "Foo", Type),
        ],
    );
    check(
        "java",
        "@Override public String toString() { return \"\"\"\nhi \"there\"\n\"\"\"; }",
        &[
            (0, "@Override", Attribute),
            (0, "String", Type),
            (0, "toString", Function),
            (1, "there", String),
            (2, ";", Operator),
        ],
    );
    check(
        "go",
        "func (r *T) Name(a int) string { return `x\ny` } // z",
        &[
            (0, "func", Keyword),
            (0, "Name", Function),
            (0, "int", Type),
            (1, "y", String),
            (1, "// z", Comment),
        ],
    );
    check(
        "rust",
        "fn main<'a>(x: &'a str) { let c = 'a'; println!(\"{x}\"); } /* a /* b */ c */ let\nlet r = r#\"a \" b\"#; if a != b {} x.await",
        &[
            (0, "fn", Keyword),
            (0, "main", Function),
            (0, "'a>", Label),
            (0, "str", Type),
            (0, "'a';", Character),
            (0, "println!", Builtin),
            (0, "{x}", Escape),
            (0, "c */", Comment),
            (0, "let", Keyword),
            (1, "b\"#", String),
            (1, "if", Keyword),
            (1, "!=", Operator),
            (1, "await", Keyword),
        ],
    );
    check(
        "swift",
        "let s = \"a \\(b + 1) c\"; func go() {}",
        &[
            (0, "let", Keyword),
            (0, "b +", Default),
            (0, "1", Number),
            (0, "c\"", String),
            (0, "go", Function),
        ],
    );
    check(
        "kotlin",
        "fun f(a: Int) = \"$a ${a + 1}\" // c",
        &[
            (0, "f(", Function),
            (0, "Int", Type),
            (0, "$a", Variable),
            (0, "1", Number),
            (0, "// c", Comment),
        ],
    );
}

#[test]
fn scripting() {
    check(
        "javascript",
        "const a = `x ${b({c: 1})} y\nz`; let r = /[/\"]+/g; q = a / 2 / b; class A extends B {}\nx.class = \"it's\"; return /re/;",
        &[
            (0, "const", Keyword),
            (0, "x ", String),
            (0, "1", Number),
            (0, " y", String),
            (1, "z", String),
            (1, "let", Keyword),
            (1, "/[/", Regex),
            (1, "/ 2", Operator),
            (1, "2", Number),
            (1, "A ", Type),
            (2, "class", Default),
            (2, "'s", String),
            (2, "/re/", Regex),
        ],
    );
    check(
        "typescript",
        "interface A { b: number } // c\nlet x: Array<string> = [];",
        &[
            (0, "interface", Keyword),
            (0, "A", Type),
            (0, "number", Type),
            (1, "string", Type),
            (1, "x", Default),
        ],
    );
    check(
        "tsx",
        "return <div className=\"a\" on={() => 1}>{x}</div>;",
        &[
            (0, "<div", Tag),
            (0, "className", Attribute),
            (0, "\"a\"", String),
            (0, "1", Number),
            (0, "</div", Tag),
        ],
    );
    check(
        "python",
        "@dec\nasync def foo(self, x=1.5e3):\n    \"\"\"doc\n    more\"\"\"\n    return f\"{x!r:>{w}} {{a}}\" + 'b' # c\nclass Foo(Base): pass",
        &[
            (0, "@dec", Attribute),
            (1, "async", Keyword),
            (1, "foo", Function),
            (1, "self", Variable),
            (1, "1.5e3", Number),
            (2, "doc", String),
            (3, "more", String),
            (4, "return", Keyword),
            (4, "x!", Default),
            (4, "{{", Escape),
            (4, "a}", String),
            (4, "# c", Comment),
            (5, "Foo", Type),
        ],
    );
    check(
        "ruby",
        "def foo?(a) = \"x#{a + 1}y\" if :sym\nx = <<~EOS + 'z'\n  body #{a}\n  EOS\nputs a # c",
        &[
            (0, "foo?", Function),
            (0, "1", Number),
            (0, "y\"", String),
            (0, ":sym", Constant),
            (1, "<<~EOS", Label),
            (1, "'z'", String),
            (2, "body", String),
            (3, "EOS", Label),
            (4, "puts", Builtin),
            (4, "# c", Comment),
        ],
    );
    check(
        "bash",
        "if [ $# -gt 1 ]; then # c\ncat <<EOF | grep x\n$HOME is \"home\"\nEOF\necho \"${a[0]} $(ls -l)\" 'b'; fi\nfoo() { echo a#b; }",
        &[
            (0, "if", Keyword),
            (0, "$#", Variable),
            (0, "# c", Comment),
            (1, "<<EOF", Label),
            (1, "grep", Builtin),
            (2, "$HOME", Variable),
            (2, "is", String),
            (3, "EOF", Label),
            (4, "${a[0]}", Variable),
            (4, "ls", Builtin),
            (4, "fi", Keyword),
            (5, "foo", Function),
            (5, "#b", Default),
        ],
    );
    check(
        "powershell",
        "function Get-Thing { param([string]$a) Write-Host \"x $a\" -Foo } <# c\n#> if ($a -eq 1) {}",
        &[
            (0, "Get-Thing", Function),
            (0, "[string]", Type),
            (0, "$a)", Variable),
            (0, "Write-Host", Builtin),
            (0, "-Foo", Attribute),
            (0, "<# c", Comment),
            (1, "if", Keyword),
            (1, "-eq", Operator),
        ],
    );
    check(
        "batch",
        "@echo off\nREM note\nset X=%PATH%\n:label\ngoto label\n:: c",
        &[
            (1, "note", Comment),
            (2, "set", Builtin),
            (2, "%PATH%", Variable),
            (3, ":label", Label),
            (4, "goto", Keyword),
            (4, "label", Label),
            (5, "c", Comment),
        ],
    );
    check(
        "perl",
        "my $x = $h{a} =~ s/a\\/b/c/g; # c\nprint <<\"END\";\n$x y\nEND\nsub foo { }",
        &[
            (0, "my", Keyword),
            (0, "$x", Variable),
            (0, "s/a", Regex),
            (0, "# c", Comment),
            (2, "y", String),
            (3, "END", Label),
            (4, "foo", Function),
        ],
    );
    check(
        "lua",
        "local s = [==[ a ]] \n b ]==] --[[ c\n d ]] return x -- e",
        &[
            (0, "a ]]", String),
            (1, "b", String),
            (1, "c", Comment),
            (2, "d", Comment),
            (2, "return", Keyword),
            (2, "-- e", Comment),
        ],
    );
}

#[test]
fn data_and_queries() {
    check(
        "sql",
        "SELECT count(*) FROM \"t\" WHERE a = 'it''s' -- c\n/* x\n*/ CREATE TABLE t (id INTEGER);",
        &[
            (0, "SELECT", Keyword),
            (0, "count", Builtin),
            (0, "''", Escape),
            (0, "-- c", Comment),
            (1, "x", Comment),
            (2, "INTEGER", Type),
        ],
    );
    check(
        "json",
        "{\"a\": \"b\\n\", \"c\": [1, true]}",
        &[
            (0, "\"a\"", Attribute),
            (0, "\"b", String),
            (0, "\\n", Escape),
            (0, "1", Number),
            (0, "true", Constant),
        ],
    );
    check(
        "yaml",
        "# c\nkey: value # d\nlist:\n  - \"a: b\"\n  - http://x#y\nit: don't",
        &[
            (0, "c", Comment),
            (1, "key", Attribute),
            (1, "value", Default),
            (1, "# d", Comment),
            (3, "a:", String),
            (4, "#y", Default),
            (5, "'t", Default),
        ],
    );
    check(
        "toml",
        "[a.b] # c\nx.y = \"z\"\nd = 2020-01-02\ne = [1, true]",
        &[
            (0, "[a", Heading),
            (0, "# c", Comment),
            (1, "\"z\"", String),
            (2, "2020", Constant),
            (3, "true", Constant),
        ],
    );
    check(
        "ini",
        "; c\n[s]\nkey = 5\nurl=a;b",
        &[
            (0, "; c", Comment),
            (1, "[s]", Heading),
            (2, "key", Attribute),
            (2, "5", Number),
            (3, ";b", Default),
        ],
    );
    check(
        "css",
        "a:hover, .cls > #id { color: #fff; margin: -1.5em !important; --x: url(a.png) }\n@media (min-width: 10px) {}",
        &[
            (0, ":hover", Keyword2),
            (0, ".cls", Type),
            (0, "#id", Label),
            (0, "color", Attribute),
            (0, "#fff", Number),
            (0, "-1.5em", Number),
            (0, "!important", Keyword),
            (0, "--x", Variable),
            (1, "@media", Preprocessor),
        ],
    );
    check(
        "diff",
        "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@ fn\n-old\n+new\n same",
        &[
            (0, "diff", Heading),
            (1, "---", Strong),
            (3, "@@", Label),
            (4, "-old", Deleted),
            (5, "+new", Inserted),
            (6, "same", Default),
        ],
    );
}

#[test]
fn other_languages() {
    check(
        "pascal",
        "{ c } BEGIN x := $FF; s := 'it''s' END.",
        &[
            (0, "c", Comment),
            (0, "BEGIN", Keyword),
            (0, "$FF", Number),
            (0, "''", Escape),
            (0, "END", Keyword),
        ],
    );
    check(
        "haskell",
        "f' :: Int -> Int -- c\nx = {- a {- b -} c -} 'a'",
        &[
            (0, "f'", Function),
            (0, "Int", Type),
            (0, "-- c", Comment),
            (1, "c -", Comment),
            (1, "'a'", Character),
        ],
    );
    check(
        "lisp",
        "(defun foo-bar (x) \"s\" #\\a) ; c",
        &[
            (0, "defun", Keyword),
            (0, "foo-bar", Function),
            (0, "\"s\"", String),
            (0, "#\\a", Character),
            (0, "; c", Comment),
        ],
    );
    check(
        "vb",
        "Dim x As Integer ' c\nx = \"a\"\"b\" & &HFF REM d",
        &[
            (0, "Dim", Keyword),
            (0, "Integer", Type),
            (0, "' c", Comment),
            (1, "\"\"", Escape),
            (1, "&HFF", Number),
            (1, "REM d", Comment),
        ],
    );
    check(
        "matlab",
        "x = a'; y = 'str'; % c\n%{\nz\n%}\nend",
        &[
            (0, "';", Operator),
            (0, "'str'", String),
            (0, "% c", Comment),
            (2, "z", Comment),
            (4, "end", Keyword),
        ],
    );
    check(
        "latex",
        "\\section{Intro} % c\n$a+b$ \\textbf{x} \\% y",
        &[
            (0, "Intro", Heading),
            (0, "% c", Comment),
            (1, "a+b", String),
            (1, "\\textbf", Keyword),
            (1, "\\%", Escape),
            (1, "y", Default),
        ],
    );
    check(
        "makefile",
        "all: a.o $(B)\n\tcc -o $@ # c\nX := 1",
        &[
            (0, "all", Function),
            (0, "$(B)", Variable),
            (1, "$@", Variable),
            (1, "# c", Comment),
            (2, "X", Variable),
        ],
    );
    check(
        "dockerfile",
        "FROM rust:1 AS build\nRUN echo \"a\" # c",
        &[
            (0, "FROM", Keyword),
            (0, "rust:1", String),
            (0, "build", Label),
            (1, "RUN", Keyword),
            (1, "echo", Builtin),
        ],
    );
    check(
        "fortran77",
        "C comment\n      INTEGER X\n  100 CONTINUE",
        &[
            (0, "comment", Comment),
            (1, "INTEGER", Type),
            (2, "100", Label),
            (2, "CONTINUE", Keyword),
        ],
    );
    check(
        "cobol",
        "000100* note\n       MOVE \"A\" TO X.",
        &[
            (0, "note", Comment),
            (1, "MOVE", Keyword),
            (1, "\"A\"", String),
        ],
    );
    check(
        "vhdl",
        "signal a : std_logic := '1'; -- c\nif clk'event then",
        &[
            (0, "signal", Keyword),
            (0, "std_logic", Type),
            (0, "'1'", Character),
            (0, "-- c", Comment),
            (1, "'event", Attribute),
        ],
    );
    check(
        "verilog",
        "assign x = 8'hFF; // c\n`define A",
        &[
            (0, "assign", Keyword),
            (0, "8'hFF", Number),
            (1, "`define", Preprocessor),
        ],
    );
    check(
        "assembly",
        "start: mov eax, 0FFh ; c\nsection .text",
        &[
            (0, "start", Label),
            (0, "mov", Keyword),
            (0, "eax", Variable),
            (0, "0FFh", Number),
            (0, "; c", Comment),
            (1, ".text", Preprocessor),
        ],
    );
    check(
        "elixir",
        "defmodule A do\n  def f(x), do: \"a#{x}\" |> g(:b) # c",
        &[
            (0, "A", Type),
            (1, "f(", Function),
            (1, "do:", Label),
            (1, ":b", Constant),
            (1, "# c", Comment),
        ],
    );
    check(
        "clojure",
        "(defn f [x] (:key x) \\a) ; c",
        &[
            (0, "defn", Keyword),
            (0, "f ", Function),
            (0, ":key", Constant),
            (0, "\\a", Character),
        ],
    );
    check(
        "intel-hex",
        ":10010000214601360121470136007EFE09D2190140\nbad",
        &[
            (0, ":", Operator),
            (0, "0100", Label),
            (0, "40", Comment),
            (1, "bad", Error),
        ],
    );
    check(
        "error-list",
        "src/a.c:10:5: error: bad\nb.c(3) : warning C1",
        &[
            (0, "src/a.c", Link),
            (0, ":10", Number),
            (0, "error", Error),
            (1, "warning", Changed),
        ],
    );
    check(
        "registry",
        "[HKEY_CURRENT_USER\\A]\n\"x\"=dword:0000ffff",
        &[
            (0, "HKEY", Heading),
            (1, "\"x\"", Attribute),
            (1, "dword", Type),
            (1, "0000ffff", Number),
        ],
    );
    check(
        "forth",
        ": sq dup * ; \\ c\n( note ) 5 .",
        &[
            (0, "sq", Function),
            (0, "dup", Builtin),
            (0, "\\ c", Comment),
            (1, "note", Comment),
        ],
    );
    check(
        "csv",
        "a,\"b,c\",d",
        &[(0, "a", Type), (0, "b,c", String), (0, "d", Keyword)],
    );
    check(
        "graphql",
        "type A @x { b: Int! } # c",
        &[
            (0, "A", Type),
            (0, "@x", Attribute),
            (0, "Int", Type),
            (0, "# c", Comment),
        ],
    );
    check(
        "nix",
        "a = ''x ${b} ''; # c",
        &[
            (0, "a", Attribute),
            (0, "x", String),
            (0, "b}", Default),
            (0, "# c", Comment),
        ],
    );
    check(
        "zig",
        "const a = @import(\"std\"); // c\n\\\\raw \" text",
        &[
            (0, "const", Keyword),
            (0, "@import", Builtin),
            (1, "text", String),
        ],
    );
    check(
        "ansi",
        "\u{1b}[31mred\u{1b}[0m x",
        &[(0, "red", Error), (0, " x", Default)],
    );
}

#[test]
fn strings_continue_only_when_allowed() {
    let lines = lex("c", "\"open\nint x;\n\"a \\\nint\";\nint");
    assert_eq!(lines[1].style_of("int"), Type);
    assert_eq!(lines[3].style_of("int"), String);
    assert_eq!(lines[4].style_of("int"), Type);
}

#[test]
fn states_are_shared_and_restartable() {
    let lines = lex("rust", "/* a\nb\nc */ fn\nfn");
    assert_eq!(lines[0].result.state, lines[1].result.state);
    assert_ne!(lines[0].result.state.0, 0);
    assert_eq!(lines[2].result.state.0, 0);
    assert_eq!(lines[3].style_of("fn"), Keyword);
}

#[test]
fn case_insensitive_words_keep_other_text_exact() {
    let definition = bytepad_syntax::LanguageDef::from_toml(
        "id = 'x'\nname = 'X'\ncase_sensitive = false\nline_comments = 'REM'\nkeywords = [{ words = 'foo' }, { style = 'type', prefix = true, words = 'ab' }]",
    )
    .unwrap();
    let lines = lex_user(definition, "FOO remark abacus rem FOO");
    assert_eq!(lines[0].style_of("FOO"), Keyword);
    assert_eq!(lines[0].style_of("remark"), Default);
    assert_eq!(lines[0].style_of("abacus"), Type);
    assert_eq!(lines[0].style_of("rem FOO"), Comment);
}
