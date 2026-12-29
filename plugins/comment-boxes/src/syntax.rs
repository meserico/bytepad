#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Comment {
    pub open: &'static str,
    pub close: &'static str,
}

const LINE: [(&str, &str); 15] = [
    (
        "//",
        "actionscript asciidoc ballerina bicep c cpp csharp cypher d dart dot escript fsharp gleam glsl go gradle groovy \
         gui4cli haxe hlsl java javascript json5 jsx kotlin less objective-c odin oscript pascal php protobuf rc \
         rescript rust sass scala scss solidity structured-text stylus swift thrift tsx typescript v vala verilog wgsl \
         zig",
    ),
    (
        "--",
        "ada asn1 elm haskell lua mysql plsql postgresql purescript sql sqlite tsql vhdl",
    ),
    (
        ";",
        "assembly autohotkey autoit blitzbasic clojure csound desktop editorconfig emacs-lisp gcode gitconfig hollywood \
         ini inno kixtart lisp llvm nsis purebasic racket rebol registry scheme spice systemd",
    ),
    (";;", "wasm"),
    (
        "%",
        "bibtex erlang latex matlab mmix postscript prolog tex txt2tags visual-prolog",
    ),
    ("%%", "mermaid"),
    ("'", "vb vbscript freebasic plantuml"),
    ("!", "fortran fortran77"),
    ("\"", "vim"),
    ("rem", "batch"),
    ("|", "baanc"),
    ("\\", "forth nncrontab"),
    ("*>", "cobol"),
    ("..", "restructuredtext"),
    ("#", "coffeescript ruby crystal julia nim raku powershell"),
];

const BLOCK: [(&str, &str, &str); 5] = [
    (
        "<!--",
        "-->",
        "asp astro erb handlebars html jsp liquid markdown svelte svg vue xml xslt blade django ejs jinja twig",
    ),
    ("/*", "*/", "css sas"),
    ("(*", "*)", "ocaml"),
    ("\"", "\"", "smalltalk"),
    ("/*", "*/", "json"),
];

pub fn comment_of(language: &str) -> Comment {
    let has = |list: &str| list.split_whitespace().any(|id| id == language);
    if let Some((open, _)) = LINE.iter().find(|(_, list)| has(list)) {
        return Comment { open, close: "" };
    }
    match BLOCK.iter().find(|(_, _, list)| has(list)) {
        Some((open, close, _)) => Comment { open, close },
        None => Comment { open: "#", close: "" },
    }
}
