# Language definitions
Highlighting, folding, completion words, call signatures and the symbol list all come from one TOML definition per language. Built-in languages (`crates/bytepad-syntax/languages/`) and languages created in the application use the same format. The file name of a built-in definition is its `id`; a build script embeds the files and indexes their names, so nothing is parsed until a language is used.

## Example
```toml
id = "recipe"
name = "Recipe"
extensions = "recipe rcp"
first_line = ['^#!.*\brecipe\b']
line_comments = "#"
block_comments = [{ open = "/*", close = "*/", nested = true }]
operators = "+ - = : ( ) { }"
calls = true

strings = [
  { open = '"', close = '"', escape = '\', interpolation = [{ open = "${", close = "}" }] },
  { open = "'", close = "'", doubled = true },
]

keywords = [
  { style = "keyword", next = "function", words = "step" },
  { style = "keyword", words = "if else end repeat" },
  { style = "type", words = "gram litre minute" },
  { style = "user1", prefix = true, words = "opt_" },
]

rules = [
  { pattern = '^\s*(@\w+)\s+(.*)', styles = ["attribute", "string"] },
]

fold.pairs = [
  { open = "{", close = "}" },
  { open = "if", middle = "else", close = "end" },
]

symbols = [{ pattern = '^\s*step\s+(\w+)' }]

[signatures]
bake = ["temperature, minutes"]
```

## Word lists
`extensions`, `filenames`, `words`, `line_comments`, `doc_comments`, `operators`, `void_tags`, `replace`, `numbers.prefixes` and the fold pairs are lists of words. Write them as one string separated by white space, or as an array when a word contains a space.

## General
| Key | Meaning |
| --- | --- |
| `id`, `name` | Identifier and display name. An `id` starting with `_` marks a shared base that is not listed. |
| `extends` | Parent language, see below. |
| `replace` | Keys that must not be inherited from the parent. |
| `extensions`, `filenames` | Without the leading dot; a file name may end with `*`. Case is ignored. |
| `first_line` | Patterns that recognise a file by its first line. |
| `hints`, `priority` | Decide between languages that share an extension. |
| `case_sensitive` | Default `true`. Applies to words, tokens and patterns. |
| `word_chars`, `word_starts` | Extra ASCII characters allowed inside a word or at its start. |
| `member_access` | After one of these characters a word is never a keyword (`object.class`). |
| `calls` | Style a word followed by `(` as a function. |
| `case_styles` | Style `Capitalised` words as types and `UPPER` words as constants. |
| `auto_close` | `{ open, close }` pairs the editor closes while typing. |

## Comments and strings
`line_comment_position` is `anywhere`, `after_space` or `line_start`. The entries of `block_comments` accept `open`, `close`, `nested`, `line_start`, `pattern` and `style`.

The entries of `strings` accept:

| Key | Meaning |
| --- | --- |
| `open`, `close` | Delimiters. An empty `close` runs to the end of the line. |
| `pattern` | `open` is a regular expression and `$1`…`$9` in `close` repeat its groups. |
| `escape` | Escape character. At the end of a line it continues the string. |
| `doubled` | A doubled `close` is an escaped delimiter. |
| `multiline`, `nested` | The string may span lines, or contain itself. |
| `heredoc` | The body starts on the next line and ends on a line that starts with `close`. |
| `interpolation` | `{ open, close }` regions that contain code of the same language. |
| `inner` | Rules applied inside the string. |

## Numbers
`numbers` has `enabled`, `leading_dot`, `separators` (characters allowed between digits) and `prefixes` (`0x`, `&h`, `$`…).

## Rules
A rule matches a regular expression at the current position and wins over every other token. `style` styles the match and `styles` its groups in order. With `lookahead` only the text up to the last group is consumed. With `expression_start` the rule is ignored after a value, which tells a regular expression literal from a division. `^` and `$` are the ends of the line. Matching stops after the first 32 KiB of a line.

## Folding
| Key | Meaning |
| --- | --- |
| `fold.pairs` | `open`, `middle` and `close` words or symbols. Strings and comments never fold. |
| `fold.line_open`, `fold.line_close` | Patterns tested once per line; a line may match both. |
| `fold.sections` | `{ pattern, level }` headings. With `level_from_match` the level is the length of group 1. |
| `fold.comments` | Fold block comments, default `true`. |
| `fold.indentation` | Fold by indentation instead. |

## Embedded languages
| Key | Meaning |
| --- | --- |
| `open`, `close` | Patterns; `$1` in `close` and `language` repeats a group of `open`. |
| `tag` | The content of this markup element instead of `open`. A `lang` or `type` attribute may select another language. |
| `language` | Identifier, extension or name. An empty or unknown language is plain text. |
| `anywhere` | Also recognised inside strings, comments and other embedded languages of the host. |
| `balanced` | `close` is literal text and the brackets inside are counted. |
| `style`, `body_style`, `fold` | Style of the delimiters, style of plain content, and folding. |

`markup = true` enables tags, attributes and entities. `void_tags` lists elements that do not fold.

## Symbols
A symbol has a `pattern`, a `kind` (`function`, `class`, `heading`, `section`, `other`), the `group` that holds the name (default 1) and an optional `level_group` whose length is the nesting level. Without it the indentation decides the parent.

## Inheritance
`extends` starts from another language. `keywords`, `rules`, `embedded`, `symbols` and `signatures` are added in front of the inherited ones, so the child wins. The tables `numbers` and `fold` are merged key by key. Every other key replaces the inherited value. Names, extensions and detection patterns are never inherited.

## Detection
1. Exact file name, then file name prefix.
2. Longest extension. For a shared extension, a language whose `hints` or `first_line` matches the first line wins, then the highest `priority`.
3. First line.

User languages are tried before built-in ones at every step, and a user language with a built-in `id` replaces it. The shared extensions are `.cls` (Visual Basic, LaTeX), `.m` (Objective-C, MATLAB), `.pl` (Perl, Prolog), `.pp` (Pascal, Puppet) and `.v` (Verilog, V).

## Styles
`default` `comment` `doc_comment` `keyword` `keyword2` `type` `builtin` `string` `character` `escape` `number` `operator` `preprocessor` `function` `variable` `constant` `tag` `attribute` `entity` `heading` `emphasis` `strong` `link` `inserted` `deleted` `changed` `label` `regex` `error` `user1` `user2` `user3` `user4`

## Importing
`import_udl_xml` converts `UserLang` XML files into definitions: keyword lists, prefix mode, comments, delimiters, operators, number prefixes and folding words. Colours, nesting masks and number ranges are not imported.
