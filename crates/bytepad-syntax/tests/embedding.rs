mod common;

use bytepad_syntax::Style::*;
use common::lex;

#[test]
fn html_embeds_scripts_and_styles() {
    let lines = lex(
        "html",
        "<!DOCTYPE html>\n<a href=\"x&amp;y\" hidden>if &lt; <br/></a> <!-- c\n--> <script>const a = 1; // </script><b>\n<style>\na { color: red }\n</style>\n<script lang=\"ts\">\nlet x: number;</script>",
    );
    assert_eq!(lines[0].style_of("<!DOCTYPE"), Preprocessor);
    assert_eq!(lines[1].style_of("<a"), Tag);
    assert_eq!(lines[1].style_of("href"), Attribute);
    assert_eq!(lines[1].style_of("&amp;"), Entity);
    assert_eq!(lines[1].style_of("if"), Default);
    assert_eq!(lines[1].style_of("&lt;"), Entity);
    assert_eq!(lines[1].style_of("<!-- c"), Comment);
    assert_eq!(lines[2].style_of("const"), Keyword);
    assert_eq!(lines[2].style_of("// "), Comment);
    assert_eq!(lines[2].style_of("</script"), Tag);
    assert_eq!(lines[2].style_of("<b"), Tag);
    assert_eq!(lines[4].style_of("color"), Attribute);
    assert_eq!(lines[5].style_of("</style"), Tag);
    assert_eq!(lines[7].style_of("number"), Type);
    assert_eq!(lines[7].style_of("</script"), Tag);
}

#[test]
fn php_switches_in_and_out_of_html() {
    let lines = lex(
        "php",
        "<p class=\"<?= $a ?>b\">\n<?php // note ?><i>\n<?php\nfunction foo($x) { return \"a $x {$y['k']}\"; }\necho <<<EOT\nhi $x\nEOT;\n?>\n<script>let a = <?php echo 1; ?> + 2;</script>",
    );
    assert_eq!(lines[0].style_of("class"), Attribute);
    assert_eq!(lines[0].style_of("$a"), Variable);
    assert_eq!(lines[0].style_of("b\""), String);
    assert_eq!(lines[1].style_of("note"), Comment);
    assert_eq!(lines[1].style_of("?>"), Preprocessor);
    assert_eq!(lines[1].style_of("<i"), Tag);
    assert_eq!(lines[3].style_of("function"), Keyword);
    assert_eq!(lines[3].style_of("foo"), Function);
    assert_eq!(lines[3].style_of("$x {"), Variable);
    assert_eq!(lines[3].style_of("'k'"), String);
    assert_eq!(lines[5].style_of("hi"), String);
    assert_eq!(lines[5].style_of("$x"), Variable);
    assert_eq!(lines[6].style_of("EOT"), Label);
    assert_eq!(lines[7].style_of("?>"), Preprocessor);
    assert_eq!(lines[8].style_of("let"), Keyword);
    assert_eq!(lines[8].style_of("echo"), Keyword);
    assert_eq!(lines[8].style_of("2"), Number);
    assert_eq!(lines[8].style_of("</script"), Tag);
}

#[test]
fn markdown_fences_use_the_named_language() {
    let lines = lex(
        "markdown",
        "# Title\n**b** and *i* `c` [t](u)\n```rust\nfn main() {}\n```\n~~~py\ndef f(): pass\n~~~\n```\n# plain\n```\ntext",
    );
    assert_eq!(lines[0].style_of("Title"), Heading);
    assert_eq!(lines[1].style_of("**b"), Strong);
    assert_eq!(lines[1].style_of("*i"), Emphasis);
    assert_eq!(lines[1].style_of("`c`"), String);
    assert_eq!(lines[1].style_of("(u)"), Link);
    assert_eq!(lines[2].style_of("```"), Label);
    assert_eq!(lines[3].style_of("fn"), Keyword);
    assert_eq!(lines[4].style_of("```"), Label);
    assert_eq!(lines[6].style_of("def"), Keyword);
    assert_eq!(lines[9].style_of("# plain"), Default);
    assert_eq!(lines[11].result.state, lines[0].result.state);
}

#[test]
fn templates_and_components() {
    let vue = lex(
        "vue",
        "<template><p :a=\"b\">{{ x + 1 }}</p></template>\n<script setup lang=\"ts\">\nconst a: string = '';\n</script>",
    );
    assert_eq!(vue[0].style_of("1"), Number);
    assert_eq!(vue[0].style_of("</p"), Tag);
    assert_eq!(vue[2].style_of("string"), Type);
    let svelte = lex("svelte", "<b on:click={() => { go(1) }}>{x}</b>");
    assert_eq!(svelte[0].style_of("1"), Number);
    assert_eq!(svelte[0].style_of("</b"), Tag);
    let jinja = lex(
        "jinja",
        "{# c #}{% if user %}<b>{{ name|upper }}</b>{% endif %}",
    );
    assert_eq!(jinja[0].style_of("c #"), Comment);
    assert_eq!(jinja[0].style_of("if"), Keyword);
    assert_eq!(jinja[0].style_of("upper"), Builtin);
    assert_eq!(jinja[0].style_of("<b"), Tag);
    let jsp = lex("jsp", "<%-- c --%><% int x = 1; %><p>${a}</p>");
    assert_eq!(jsp[0].style_of("c -"), Comment);
    assert_eq!(jsp[0].style_of("int"), Type);
    assert_eq!(jsp[0].style_of("<p"), Tag);
    let erb = lex("erb", "<% if x %><b><%= \"y\" %></b><% end %>");
    assert_eq!(erb[0].style_of("if"), Keyword);
    assert_eq!(erb[0].style_of("\"y\""), String);
}

#[test]
fn unknown_fence_language_is_plain() {
    let lines = lex("markdown", "```nothing-known\nfn \"a\" 1\n```\n# T");
    assert!(lines[1].spans.is_empty());
    assert_eq!(lines[3].style_of("T"), Heading);
}
