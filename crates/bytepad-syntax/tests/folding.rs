mod common;

use bytepad_syntax::LanguageRegistry;
use common::{depth, folds, lex};

#[test]
fn brackets_ignore_strings_and_comments() {
    let lines = lex(
        "c",
        "int f() {\n  s = \"{\"; // {\n  c = '{'; /* { */\n} else {\n}",
    );
    assert_eq!(folds(&lines), [(1, 0), (0, 0), (0, 0), (0, -1), (-1, -1)]);
}

#[test]
fn block_comments_and_directives_fold() {
    let lines = lex("cpp", "/* a\n b */\n#if A\n#else\n#endif");
    assert_eq!(folds(&lines), [(1, 0), (-1, -1), (1, 0), (0, -1), (-1, -1)]);
}

#[test]
fn keyword_pairs_fold() {
    let bash = lex(
        "bash",
        "if a; then\nfor x in y; do\ndone\nelse\nfi\ncase x in\nesac",
    );
    assert_eq!(
        folds(&bash),
        [(1, 0), (1, 0), (-1, -1), (0, 0), (-1, -1), (1, 0), (-1, -1)]
    );
    let pascal = lex("pascal", "Begin\n  'begin'\nEND;");
    assert_eq!(folds(&pascal), [(1, 0), (0, 0), (-1, -1)]);
}

#[test]
fn balanced_sources_end_at_depth_zero() {
    for (id, source) in [
        (
            "ruby",
            "class A\n  def b\n    return 1 if x\n    y = if z\n      1\n    end\n    while q do\n    end\n    [1].each do |v|\n    end\n  end\n  def c = 2\nend",
        ),
        (
            "lua",
            "local function f()\n  for i = 1, 2 do\n    while x do end\n    if a then b() elseif c then d() end\n  end\n  repeat until x\nend",
        ),
        (
            "vb",
            "Public Class A\n  Sub B()\n    If x Then\n      y()\n    ElseIf z Then\n    Else\n    End If\n    If q Then w()\n    For i = 1 To 2\n    Next\n    Exit Sub\n  End Sub\nEnd Class",
        ),
        (
            "fortran",
            "module m\ncontains\nsubroutine s(a)\n  do i = 1, 2\n    if (a) then\n    else if (b) then\n    else\n    end if\n    if (a) x = 1\n  end do\nend subroutine s\ninteger function f(x)\nend function\nend module",
        ),
        (
            "vhdl",
            "entity e is\nend entity;\narchitecture a of e is\nbegin\n  p: process(clk)\n  begin\n    if x then\n    elsif y then\n    else\n    end if;\n  end process;\nend a;",
        ),
        (
            "ada",
            "procedure P is\nbegin\n  if X then\n    null;\n  else\n    null;\n  end if;\nend P;",
        ),
        (
            "matlab",
            "function f(x)\n  if x\n    y = a(end);\n  end\nend",
        ),
        (
            "elixir",
            "defmodule A do\n  def f(x) do\n    if x, do: 1\n    fn a -> a end\n  end\nend",
        ),
        ("erlang", "-module(a).\nf(X) ->\n  X.\ng() -> ok."),
        (
            "html",
            "<div>\n<img src=\"a\">\n<br/>\n<ul><li>a<li>b</ul>\n</div>",
        ),
        ("xml", "<?xml version=\"1.0\"?>\n<a>\n<b c=\"d\"\n/>\n</a>"),
        ("latex", "\\begin{a}\n\\end{a}"),
        ("cmake", "if(A)\nelseif(B)\nelse()\nendif()"),
        (
            "plsql",
            "begin\n  if a then\n    b;\n  end if;\n  for i in 1..2 loop\n    c;\n  end loop;\nend;",
        ),
        ("tsql", "begin\n select case when a then b end\nend"),
        (
            "verilog",
            "module m;\nalways @(x) begin\n case (y)\n endcase\nend\nendmodule",
        ),
        ("nsis", "Section \"a\"\n!ifdef X\n!endif\nSectionEnd"),
        (
            "autoit",
            "Func a()\n If x Then\n Else\n EndIf\n If y Then z()\nEndFunc",
        ),
        (
            "structured-text",
            "FUNCTION_BLOCK A\nVAR_INPUT\nEND_VAR\nIF x THEN\nEND_IF\nEND_FUNCTION_BLOCK",
        ),
        ("kixtart", "If $a\n  While 1\n  Loop\nEndIf"),
        ("julia", "function f(x)\n  if x\n    a[end]\n  end\nend"),
        ("fish", "function a\n if x\n else if y\n end\nend"),
        ("vim", "function! A()\n  if x\n  else\n  endif\nendfunction"),
    ] {
        let lines = lex(id, source);
        assert_eq!(depth(&lines), 0, "{id}: {:?}", folds(&lines));
        assert!(
            folds(&lines)[0].0 >= 0 && depth(&lines[..lines.len() / 2]) >= 0,
            "{id}: {:?}",
            folds(&lines)
        );
    }
}

#[test]
fn sections_fold_until_the_next_one() {
    let ini = lex("ini", "[a]\nx=1\n[b]\ny=2");
    assert_eq!(folds(&ini), [(1, 0), (0, 0), (0, -1), (0, 0)]);
    let markdown = lex("markdown", "# A\n## B\n### C\n## D\n# E\n```c\n# no\n```");
    assert_eq!(
        folds(&markdown),
        [
            (1, 0),
            (1, 0),
            (1, 0),
            (-1, -2),
            (-1, -2),
            (1, 0),
            (0, 0),
            (-1, -1)
        ]
    );
}

#[test]
fn indentation_languages_are_flagged() {
    let registry = LanguageRegistry::new();
    for (id, expected) in [
        ("python", true),
        ("yaml", true),
        ("fsharp", true),
        ("c", false),
        ("scss", false),
        ("sass", true),
    ] {
        assert_eq!(
            registry.get(id).unwrap().folds_by_indentation(),
            expected,
            "{id}"
        );
    }
}
