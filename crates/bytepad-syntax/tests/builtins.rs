mod common;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use bytepad_syntax::{LanguageDef, LanguageRegistry, Lexer, StateId, Style};

fn sources() -> Vec<(String, LanguageDef)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("languages");
    let mut found: Vec<_> = fs::read_dir(root)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let stem = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let source = fs::read_to_string(&path).unwrap();
            let definition =
                LanguageDef::from_toml(&source).unwrap_or_else(|e| panic!("{stem}: {e}"));
            (stem, definition)
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

#[test]
fn every_language_compiles_and_round_trips() {
    let registry = LanguageRegistry::new();
    let compiler = LanguageRegistry::new();
    let mut broken = Vec::new();
    for (stem, definition) in sources() {
        assert_eq!(stem, definition.id);
        assert_eq!(
            LanguageDef::from_toml(&definition.to_toml().unwrap()).unwrap(),
            definition
        );
        let Some(language) = registry.get(&stem) else {
            let error = compiler.add_user(definition).unwrap_err();
            broken.push(format!("{stem}: {error}"));
            continue;
        };
        let resolved = language.definition();
        assert!(resolved.extends.is_none());
        assert_eq!(
            &LanguageDef::from_toml(&resolved.to_toml().unwrap()).unwrap(),
            resolved
        );
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

#[test]
fn there_are_many_languages_with_unique_names() {
    let infos = LanguageRegistry::new().ids();
    assert!(infos.len() >= 180, "{}", infos.len());
    let ids: HashSet<&str> = infos.iter().map(|info| info.id.as_str()).collect();
    let names: HashSet<&str> = infos.iter().map(|info| info.name.as_str()).collect();
    assert_eq!((ids.len(), names.len()), (infos.len(), infos.len()));
    assert!(infos.is_sorted_by_key(|info| info.name.to_lowercase()));
    assert!(
        infos
            .iter()
            .all(|info| !info.user && !info.id.starts_with('_'))
    );
}

#[test]
fn shared_extensions_have_an_unambiguous_priority() {
    let mut owners: HashMap<String, Vec<(i32, String)>> = HashMap::new();
    let mut names: HashMap<String, String> = HashMap::new();
    for (id, definition) in sources() {
        for extension in &definition.extensions {
            let key = extension.to_lowercase();
            owners
                .entry(key)
                .or_default()
                .push((definition.priority, id.clone()));
        }
        for name in &definition.filenames {
            let previous = names.insert(name.to_lowercase(), id.clone());
            assert_eq!(previous, None, "{name}");
        }
    }
    let mut shared: Vec<&str> = Vec::new();
    for (extension, mut owners) in owners.iter().map(|(key, value)| (key, value.clone())) {
        if owners.len() > 1 {
            shared.push(extension);
            owners.sort();
            assert!(
                owners.windows(2).all(|pair| pair[0].0 < pair[1].0),
                "{extension}: {owners:?}"
            );
        }
    }
    shared.sort_unstable();
    assert_eq!(shared, ["cls", "m", "pl", "pp", "v"]);
}

#[test]
fn completion_words_are_sorted_and_unique() {
    let registry = LanguageRegistry::new();
    for info in registry.ids() {
        let language = registry.get(&info.id).unwrap();
        let words = language.completion_words();
        assert!(
            words.windows(2).all(|pair| pair[0] < pair[1]),
            "{}",
            info.id
        );
    }
    for id in ["c", "python", "php", "javascript"] {
        assert!(
            registry.get(id).unwrap().completion_words().len() > 150,
            "{id}"
        );
    }
}

struct Random(u64);

impl Random {
    fn next(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % bound
    }
}

const FRAGMENTS: &[&str] = &[
    "\"",
    "'",
    "`",
    "\"\"\"",
    "'''",
    "/*",
    "*/",
    "//",
    "#",
    "--",
    "--[[",
    "]]",
    "{",
    "}",
    "(",
    ")",
    "[",
    "]",
    "<",
    ">",
    "</",
    "/>",
    "=",
    "<?php ",
    "?>",
    "<%",
    "%>",
    "{{",
    "}}",
    "{%",
    "%}",
    "<script>",
    "</script>",
    "<style lang=\"scss\">",
    "</style>",
    "```",
    "```rust",
    "~~~",
    "${",
    "#{",
    "$(",
    "\\",
    "\\u{",
    "\\x",
    "<<EOF",
    "EOF",
    "<<'A'",
    "A",
    "r#\"",
    "\"#",
    " ",
    "\t",
    "  ",
    "end",
    "begin",
    "if",
    "fi",
    "def f",
    "class X",
    "0x1F",
    "1.5e-3",
    "1..2",
    ".5",
    "é",
    "日本",
    "🦀",
    "\u{301}",
    "\u{0}",
    "\r",
    "\x1b[31m",
    "&amp;",
    "&",
    "@",
    "%",
    "$x",
    ":",
    ";",
    ",",
    "-",
    "_",
    "word",
    "Word",
    "WORD",
    "=begin",
    "=end",
    "/re/g",
    "|",
    "!",
    "?",
    "*",
    "**",
    "+",
    "^",
    "~",
    "[section]",
    "key=",
];

#[test]
fn random_text_never_panics_and_is_deterministic() {
    let registry = LanguageRegistry::new();
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for info in registry.ids() {
        let language = registry.get(&info.id).unwrap();
        let mut lexer = Lexer::new(language, &registry);
        let mut state = StateId::default();
        let (mut spans, mut again) = (Vec::new(), Vec::new());
        for _ in 0..60 {
            let line: String = (0..random.next(14))
                .map(|_| FRAGMENTS[random.next(FRAGMENTS.len())])
                .collect();
            let result = lexer.line(&line, state, &mut spans);
            common::check_spans(&line, &spans, &info.id);
            assert!(result.fold_min <= 0 && result.fold_min <= result.fold_delta);
            assert_eq!(lexer.line(&line, state, &mut again), result);
            assert_eq!(spans, again);
            state = result.state;
        }
        lexer.line("unknown state", StateId(u32::MAX), &mut spans);
    }
}

#[test]
fn long_lines_stay_fast() {
    let registry = LanguageRegistry::new();
    let started = std::time::Instant::now();
    for (id, unit) in [
        ("javascript", "a=b/c;`x${y}`;\"s\";"),
        ("json", "{\"key\":[1,2,\"x\"]},"),
        ("html", "<a href=\"x\">y</a>&amp;"),
        ("php", "<?php echo \"$a\"; ?><b>"),
        ("markdown", "**a** _b_ [c](d) `e` "),
        ("ruby", "x /y \"#{z}\" "),
        ("css", "a{b:c;}"),
    ] {
        let mut lexer = Lexer::new(registry.get(id).unwrap(), &registry);
        let line = unit.repeat(200_000 / unit.len());
        lexer.line(&line, StateId::default(), &mut Vec::new());
    }
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
}

#[test]
fn listed_words_get_their_style() {
    let registry = LanguageRegistry::new();
    for info in registry.ids() {
        let language = registry.get(&info.id).unwrap();
        let definition = language.definition();
        if definition.markup || info.id == "spice" {
            continue;
        }
        let mut lexer = Lexer::new(language.clone(), &registry);
        let (mut spans, mut seen) = (Vec::new(), HashSet::new());
        let (mut total, mut wrong) = (0, Vec::new());
        for group in definition.keywords.iter().filter(|group| !group.prefix) {
            for word in group
                .words
                .iter()
                .filter(|word| seen.insert(word.to_lowercase()))
                .step_by(4)
            {
                lexer.line(&format!("  {word} "), StateId::default(), &mut spans);
                total += 1;
                if group.style != Style::Default
                    && !spans.iter().any(|span| span.style == group.style)
                {
                    wrong.push(word.as_str());
                }
            }
        }
        assert!(
            wrong.len() * 8 <= total,
            "{}: {wrong:?} of {total}",
            info.id
        );
    }
}
