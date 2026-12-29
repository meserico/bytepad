use bytepad_i18n::LOCALES;
use std::collections::{BTreeMap, BTreeSet};

fn placeholders(text: &str) -> BTreeSet<&str> {
    text.split('{')
        .skip(1)
        .filter_map(|part| part.split_once('}').map(|(name, _)| name))
        .collect()
}

#[test]
fn every_catalog_is_complete_and_consistent() {
    let english: BTreeMap<_, _> = LOCALES[0].entries().collect();
    let mut problems = Vec::new();
    for locale in LOCALES {
        let entries: Vec<_> = locale.entries().collect();
        let map: BTreeMap<_, _> = entries.iter().copied().collect();
        if entries.len() != map.len() {
            problems.push(format!("{}: duplicate keys", locale.code));
        }
        for (key, text) in &english {
            match map.get(key) {
                None => problems.push(format!("{}: missing {key}", locale.code)),
                Some(translated) if translated.trim().is_empty() => {
                    problems.push(format!("{}: empty {key}", locale.code));
                }
                Some(translated) if placeholders(translated) != placeholders(text) => {
                    problems.push(format!("{}: placeholders differ in {key}", locale.code));
                }
                _ => {}
            }
        }
        for key in map.keys().filter(|key| !english.contains_key(*key)) {
            problems.push(format!("{}: unknown {key}", locale.code));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn catalogs_are_really_translated() {
    let english: BTreeMap<_, _> = LOCALES[0].entries().collect();
    for locale in &LOCALES[1..] {
        let same = locale
            .entries()
            .filter(|(k, v)| english.get(k) == Some(v))
            .count();
        assert!(
            same * 4 < english.len(),
            "{}: {same} untranslated messages",
            locale.code
        );
    }
}
