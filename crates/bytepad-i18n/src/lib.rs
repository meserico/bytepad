mod bidi;

use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

type Catalog = HashMap<&'static str, &'static str>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Locale {
    pub code: &'static str,
    pub name: &'static str,
    pub right_to_left: bool,
    source: &'static str,
}

macro_rules! locales {
    ($($code:literal $name:literal $($rtl:ident)?;)*) => {
        pub static LOCALES: &[Locale] = &[$(Locale {
            code: $code,
            name: $name,
            right_to_left: locales!(@rtl $($rtl)?),
            source: include_str!(concat!("../locales/", $code, ".lang")),
        }),*];
    };
    (@rtl rtl) => { true };
    (@rtl) => { false };
}

locales! {
    "en" "English";
    "ar" "العربية" rtl;
    "bg" "Български";
    "bn" "বাংলা";
    "ca" "Català";
    "cs" "Čeština";
    "da" "Dansk";
    "de" "Deutsch";
    "el" "Ελληνικά";
    "es" "Español";
    "fa" "فارسی" rtl;
    "fi" "Suomi";
    "fr" "Français";
    "he" "עברית" rtl;
    "hi" "हिन्दी";
    "hr" "Hrvatski";
    "hu" "Magyar";
    "id" "Bahasa Indonesia";
    "it" "Italiano";
    "ja" "日本語";
    "ko" "한국어";
    "ms" "Bahasa Melayu";
    "nb" "Norsk bokmål";
    "nl" "Nederlands";
    "pl" "Polski";
    "pt-BR" "Português (Brasil)";
    "pt-PT" "Português (Portugal)";
    "ro" "Română";
    "ru" "Русский";
    "sk" "Slovenčina";
    "sr" "Српски";
    "sv" "Svenska";
    "th" "ไทย";
    "tr" "Türkçe";
    "uk" "Українська";
    "vi" "Tiếng Việt";
    "zh-CN" "简体中文";
    "zh-TW" "繁體中文";
}

const COUNT: usize = LOCALES.len();
static CATALOGS: [OnceLock<Catalog>; COUNT] = [const { OnceLock::new() }; COUNT];
static CURRENT: AtomicUsize = AtomicUsize::new(0);

fn parse(locale: &'static Locale) -> Catalog {
    let shape = |text: &'static str| -> &'static str {
        if !locale.right_to_left || text.contains('{') {
            return text;
        }
        match bidi::arrange(text) {
            Cow::Borrowed(same) => same,
            Cow::Owned(arranged) => arranged.leak(),
        }
    };
    locale
        .entries()
        .map(|(key, text)| (key, shape(text)))
        .collect()
}

fn catalog(index: usize) -> &'static Catalog {
    CATALOGS[index].get_or_init(|| parse(&LOCALES[index]))
}

impl Locale {
    pub fn entries(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.source
            .lines()
            .filter_map(|line| line.split_once(" = "))
    }
}

pub fn current() -> &'static Locale {
    &LOCALES[CURRENT.load(Ordering::Relaxed)]
}

pub fn select(code: &str) {
    CURRENT.store(resolve(code), Ordering::Relaxed);
}

pub fn select_system() {
    let index = sys_locale::get_locales()
        .find_map(|tag| find(&tag))
        .unwrap_or(0);
    CURRENT.store(index, Ordering::Relaxed);
}

fn resolve(code: &str) -> usize {
    find(code).unwrap_or(0)
}

fn find(tag: &str) -> Option<usize> {
    let tag = tag.replace('_', "-").to_lowercase();
    let tag = tag.split(['.', '@']).next().unwrap_or_default();
    let exact = |code: &str| {
        LOCALES
            .iter()
            .position(|l| l.code.eq_ignore_ascii_case(code))
    };
    let mut parts = tag.split('-');
    let language = parts.next()?;
    let rest: Vec<&str> = parts.collect();
    let alias = match language {
        "zh" if rest
            .iter()
            .any(|p| matches!(*p, "tw" | "hk" | "mo" | "hant")) =>
        {
            "zh-TW"
        }
        "zh" => "zh-CN",
        "pt" if rest.contains(&"pt") => "pt-PT",
        "pt" => "pt-BR",
        "no" | "nn" => "nb",
        "iw" => "he",
        "in" => "id",
        other => return exact(tag).or_else(|| exact(other)),
    };
    exact(alias)
}

pub fn tr(key: &str) -> &'static str {
    let index = CURRENT.load(Ordering::Relaxed);
    if let Some(text) = catalog(index).get(key).or_else(|| catalog(0).get(key)) {
        return text;
    }
    debug_assert!(false, "missing message: {key}");
    "?"
}

pub fn has(key: &str) -> bool {
    catalog(0).contains_key(key)
}

pub fn format(key: &str, arguments: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = String::new();
    let mut rest = tr(key);
    while let Some((before, tail)) = rest.split_once('{') {
        out.push_str(before);
        let Some((name, after)) = tail.split_once('}') else {
            out.push('{');
            rest = tail;
            break;
        };
        match arguments.iter().find(|(argument, _)| *argument == name) {
            Some((_, value)) => out.push_str(&value.to_string()),
            None => out.push_str(&format!("{{{name}}}")),
        }
        rest = after;
    }
    out.push_str(rest);
    if current().right_to_left {
        bidi::arrange(&out).into_owned()
    } else {
        out
    }
}

#[macro_export]
macro_rules! t {
    ($key:literal) => { $crate::tr($key) };
    ($key:literal, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::format($key, &[$((stringify!($name), &$value)),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_system_tags() {
        let code = |tag: &str| find(tag).map(|i| LOCALES[i].code);
        assert_eq!(code("it_IT.UTF-8"), Some("it"));
        assert_eq!(code("zh-Hant-HK"), Some("zh-TW"));
        assert_eq!(code("zh"), Some("zh-CN"));
        assert_eq!(code("pt-PT"), Some("pt-PT"));
        assert_eq!(code("pt"), Some("pt-BR"));
        assert_eq!(code("nn-NO"), Some("nb"));
        assert_eq!(code("tlh"), None);
    }
}
