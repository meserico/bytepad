use std::{collections::HashMap, fs, path::Path};

#[derive(Default)]
pub struct Strings(HashMap<String, String>);

impl Strings {
    pub fn load(folder: &Path, prefix: &str, locale: &str) -> Self {
        let language = locale.split('-').next().unwrap_or(locale);
        let mut strings = HashMap::new();
        for code in ["en", language, locale] {
            let Ok(source) = fs::read_to_string(folder.join("locales").join(format!("{code}.lang"))) else {
                continue;
            };
            for (key, text) in source.lines().filter_map(|line| line.split_once(" = ")) {
                if let Some(key) = key.strip_prefix(prefix) {
                    strings.insert(key.to_owned(), text.replace("\\n", "\n"));
                }
            }
        }
        Self(strings)
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }
}
