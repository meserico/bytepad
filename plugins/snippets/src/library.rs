use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

pub const ANY: &str = "all";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub language: String,
    pub trigger: String,
    pub body: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    own: Vec<Snippet>,
    hidden: Vec<(String, String)>,
}

static STARTER: LazyLock<Vec<Snippet>> = LazyLock::new(|| {
    let blocks = include_str!("starter.txt").split("=== ").skip(1);
    let snippets = blocks.filter_map(|block| {
        let (header, body) = block.split_once('\n')?;
        let (language, trigger) = header.trim_end().split_once(' ')?;
        Some(Snippet {
            language: language.into(),
            trigger: trigger.into(),
            body: body.replace('\r', "").trim_end_matches('\n').into(),
        })
    });
    snippets.collect()
});

pub fn language_name(id: &str) -> &str {
    let names = [
        ("bash", "Bash"),
        ("c", "C"),
        ("cpp", "C++"),
        ("csharp", "C#"),
        ("css", "CSS"),
        ("go", "Go"),
        ("html", "HTML"),
        ("java", "Java"),
        ("javascript", "JavaScript"),
        ("json", "JSON"),
        ("markdown", "Markdown"),
        ("php", "PHP"),
        ("python", "Python"),
        ("ruby", "Ruby"),
        ("rust", "Rust"),
        ("sql", "SQL"),
        ("typescript", "TypeScript"),
        ("xml", "XML"),
        ("yaml", "YAML"),
    ];
    names.iter().find(|(key, _)| *key == id).map_or(id, |(_, name)| name)
}

fn related(language: &str) -> &'static [&'static str] {
    match language {
        "cpp" | "objective-c" | "arduino" => &["c"],
        "typescript" | "jsx" => &["javascript"],
        "tsx" => &["typescript", "javascript"],
        "php" | "jsp" | "asp" | "erb" | "twig" | "blade" | "liquid" | "handlebars" | "ejs" => &["html"],
        "vue" | "svelte" | "astro" => &["html", "typescript", "javascript"],
        "mysql" | "postgresql" | "plsql" | "tsql" | "sqlite" => &["sql"],
        _ => &[],
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Library {
    pub fn all(&self) -> Vec<&Snippet> {
        let replaced = |s: &&Snippet| {
            !self
                .own
                .iter()
                .any(|o| o.language == s.language && o.trigger == s.trigger)
                && !self.hidden.iter().any(|(l, t)| *l == s.language && *t == s.trigger)
        };
        let mut list: Vec<&Snippet> = self.own.iter().chain(STARTER.iter().filter(replaced)).collect();
        list.sort_by(|a, b| (&a.language, &a.trigger).cmp(&(&b.language, &b.trigger)));
        list
    }

    pub fn languages(&self, current: &str) -> Vec<String> {
        let mut list: Vec<String> = self.all().iter().map(|s| s.language.clone()).collect();
        if !current.is_empty() {
            list.push(current.into());
        }
        list.retain(|language| language != ANY);
        list.sort();
        list.dedup();
        list
    }

    pub fn find(&self, language: &str, before: &str) -> Option<&Snippet> {
        let chain: Vec<&str> = [language]
            .into_iter()
            .chain(related(language).iter().copied())
            .chain([ANY])
            .collect();
        let rank = |s: &Snippet| chain.iter().position(|language| *language == s.language);
        let fits = |s: &Snippet| {
            before
                .strip_suffix(s.trigger.as_str())
                .is_some_and(|left| !s.trigger.starts_with(is_word) || !left.ends_with(is_word))
        };
        let found = self.all().into_iter().filter(|s| fits(s));
        found
            .filter_map(|s| Some((s.trigger.len(), usize::MAX - rank(s)?, s)))
            .max_by_key(|(length, rank, _)| (*length, *rank))
            .map(|(_, _, snippet)| snippet)
    }

    pub fn save(&mut self, snippet: Snippet, replaced: Option<&Snippet>) {
        if let Some(old) = replaced
            && (&old.language, &old.trigger) != (&snippet.language, &snippet.trigger)
        {
            self.remove(old);
        }
        let same = |s: &Snippet| s.language == snippet.language && s.trigger == snippet.trigger;
        self.own.retain(|s| !same(s));
        self.hidden
            .retain(|(l, t)| (l, t) != (&snippet.language, &snippet.trigger));
        if !STARTER.contains(&snippet) {
            self.own.push(snippet);
        }
    }

    pub fn remove(&mut self, snippet: &Snippet) {
        let same = |s: &Snippet| s.language == snippet.language && s.trigger == snippet.trigger;
        self.own.retain(|s| !same(s));
        if STARTER.iter().any(same) {
            self.hidden.push((snippet.language.clone(), snippet.trigger.clone()));
        }
    }

    pub fn has_hidden(&self) -> bool {
        !self.hidden.is_empty()
    }

    pub fn restore(&mut self) {
        self.hidden.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(language: &str, trigger: &str, body: &str) -> Snippet {
        Snippet {
            language: language.into(),
            trigger: trigger.into(),
            body: body.into(),
        }
    }

    #[test]
    fn starter_set_is_complete_and_unique() {
        let library = Library::default();
        let all = library.all();
        assert_eq!(all.len(), STARTER.len());
        assert!(
            all.windows(2)
                .all(|p| (&p[0].language, &p[0].trigger) != (&p[1].language, &p[1].trigger))
        );
        assert!(all.iter().all(|s| !s.body.is_empty()));
        assert!(library.languages("text").len() >= 13);
    }

    #[test]
    fn finds_whole_triggers_of_related_languages() {
        let library = Library::default();
        assert_eq!(library.find("cpp", "  fore").unwrap().trigger, "fore");
        assert_eq!(library.find("cpp", "main").unwrap().language, "cpp");
        assert_eq!(library.find("cpp", "switch").unwrap().language, "c");
        assert!(library.find("rust", "xfn").is_none());
        assert!(library.find("rust", "éfn").is_none());
        assert_eq!(library.find("text", "(date").unwrap().language, ANY);
    }

    #[test]
    fn edits_override_and_restore() {
        let mut library = Library::default();
        let count = library.all().len();
        library.save(snippet("rust", "fn", "mine"), None);
        assert_eq!(library.find("rust", "fn").unwrap().body, "mine");
        assert_eq!(library.all().len(), count);
        let old = snippet("rust", "fn", "mine");
        library.save(snippet("rust", "func", "mine"), Some(&old));
        assert!(library.find("rust", "fn").is_none());
        library.restore();
        assert_eq!(library.all().len(), count + 1);
    }
}
