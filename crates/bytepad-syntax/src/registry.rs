use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use toml::Table;

use crate::definition::{inherit, word_values};
use crate::pattern::PatternSet;
use crate::{Language, LanguageDef, SyntaxError};

struct BuiltIn {
    id: &'static str,
    name: &'static str,
    extensions: &'static [&'static str],
    filenames: &'static [&'static str],
    first_line: &'static [&'static str],
    hints: &'static [&'static str],
    priority: i32,
    source: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/built_ins.rs"));

const MAX_ANCESTORS: usize = 16;

fn is_public(built_in: &BuiltIn) -> bool {
    !built_in.id.starts_with('_')
}

fn built_in_index(id: &str) -> Option<usize> {
    BUILT_INS
        .binary_search_by(|built_in| built_in.id.cmp(id))
        .ok()
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LanguageInfo {
    pub id: String,
    pub name: String,
    pub user: bool,
}

struct UserLanguage {
    source: Table,
    language: Arc<Language>,
}

struct FirstLineRules {
    patterns: Option<PatternSet>,
    owners: Vec<usize>,
}

struct Inner {
    built_ins: Box<[OnceLock<Option<Arc<Language>>>]>,
    user: RwLock<BTreeMap<String, UserLanguage>>,
    first_line: OnceLock<FirstLineRules>,
    plain: OnceLock<Arc<Language>>,
}

#[derive(Clone)]
pub struct LanguageRegistry(Arc<Inner>);

impl Default for LanguageRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy)]
struct Candidate<'a> {
    id: &'a str,
    priority: i32,
    hinted: bool,
}

struct Query<'a> {
    name: String,
    first_line: &'a str,
}

impl Query<'_> {
    fn is_named(&self, pattern: &str) -> bool {
        match pattern.strip_suffix('*') {
            Some(prefix) => self
                .name
                .get(..prefix.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(prefix)),
            None => self.name.eq_ignore_ascii_case(pattern),
        }
    }

    fn suffixes(&self) -> impl Iterator<Item = &str> {
        self.name
            .match_indices('.')
            .map(|(at, _)| &self.name[at + 1..])
    }

    fn hints_at(&self, patterns: &[&str]) -> bool {
        !patterns.is_empty()
            && PatternSet::new(patterns.iter().copied(), true)
                .ok()
                .flatten()
                .is_some_and(|set| set.is_match(self.first_line))
    }
}

impl LanguageRegistry {
    pub fn new() -> Self {
        Self(Arc::new(Inner {
            built_ins: BUILT_INS.iter().map(|_| OnceLock::new()).collect(),
            user: RwLock::default(),
            first_line: OnceLock::new(),
            plain: OnceLock::new(),
        }))
    }

    pub fn ids(&self) -> Vec<LanguageInfo> {
        let user = self.user();
        let mut infos: Vec<LanguageInfo> = BUILT_INS
            .iter()
            .filter(|built_in| is_public(built_in) && !user.contains_key(built_in.id))
            .map(|built_in| LanguageInfo {
                id: built_in.id.to_owned(),
                name: built_in.name.to_owned(),
                user: false,
            })
            .chain(user.values().map(|entry| LanguageInfo {
                id: entry.language.id().to_owned(),
                name: entry.language.name().to_owned(),
                user: true,
            }))
            .collect();
        infos.sort_by_cached_key(|info| (info.name.to_lowercase(), info.id.clone()));
        infos
    }

    pub fn get(&self, id: &str) -> Option<Arc<Language>> {
        if let Some(entry) = self.user().get(id) {
            return Some(Arc::clone(&entry.language));
        }
        let index = built_in_index(id)?;
        self.0.built_ins[index]
            .get_or_init(|| compile_built_in(&BUILT_INS[index]).ok().map(Arc::new))
            .clone()
    }

    pub fn detect(&self, file_name: &str, first_line: &str) -> Option<String> {
        let name = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
        let query = Query {
            name: name.to_owned(),
            first_line,
        };
        self.by_filename(&query)
            .or_else(|| self.by_extension(&query))
            .or_else(|| self.by_first_line(first_line))
    }

    pub fn add_user(&self, definition: LanguageDef) -> Result<(), SyntaxError> {
        self.add_table(definition.to_table()?)
    }

    pub fn remove_user(&self, id: &str) {
        self.user_mut().remove(id);
    }

    pub fn load_user_dir(&self, directory: &Path) -> Vec<(PathBuf, SyntaxError)> {
        let entries = match std::fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
            Err(error) => return vec![(directory.to_owned(), error.into())],
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "toml")
            })
            .collect();
        paths.sort();
        let mut failures = Vec::new();
        let mut waiting = Vec::new();
        for path in paths {
            match read_table(&path) {
                Ok(table) => waiting.push((path, table)),
                Err(error) => failures.push((path, error)),
            }
        }
        loop {
            let before = waiting.len();
            let mut orphans = Vec::new();
            waiting.retain(|(path, table)| match self.add_table(table.clone()) {
                Ok(()) => false,
                Err(error @ SyntaxError::UnknownParent(_)) => {
                    orphans.push((path.clone(), error));
                    true
                }
                Err(error) => {
                    failures.push((path.clone(), error));
                    false
                }
            });
            if waiting.is_empty() || waiting.len() == before {
                failures.append(&mut orphans);
                return failures;
            }
        }
    }

    pub(crate) fn plain(&self) -> Arc<Language> {
        Arc::clone(self.0.plain.get_or_init(|| Arc::new(Language::plain())))
    }

    pub(crate) fn get_by_alias(&self, alias: &str) -> Option<Arc<Language>> {
        let query = Query {
            name: format!(".{alias}"),
            first_line: "",
        };
        self.get(alias)
            .or_else(|| self.get(&alias.to_ascii_lowercase()))
            .or_else(|| self.get(&self.by_extension(&query)?))
            .or_else(|| {
                let named = BUILT_INS
                    .iter()
                    .find(|built_in| built_in.name.eq_ignore_ascii_case(alias))?;
                self.get(named.id)
            })
    }

    fn user(&self) -> RwLockReadGuard<'_, BTreeMap<String, UserLanguage>> {
        self.0.user.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn user_mut(&self) -> RwLockWriteGuard<'_, BTreeMap<String, UserLanguage>> {
        self.0.user.write().unwrap_or_else(PoisonError::into_inner)
    }

    fn add_table(&self, source: Table) -> Result<(), SyntaxError> {
        let id = source
            .get("id")
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if id.is_empty() {
            return Err(SyntaxError::MissingId);
        }
        let resolved = resolve(source.clone(), &|parent| {
            let user = self.user().get(parent).map(|entry| entry.source.clone());
            user.filter(|_| parent != id)
                .map_or_else(|| built_in_table(parent), Ok)
        })?;
        let language = Arc::new(Language::compile(resolved.try_into()?)?);
        self.user_mut()
            .insert(id, UserLanguage { source, language });
        Ok(())
    }

    fn by_filename(&self, query: &Query) -> Option<String> {
        let user = self.user();
        let own = user.iter().find(|(_, entry)| {
            let names = &entry.language.definition().filenames;
            names.iter().any(|name| query.is_named(name))
        });
        if let Some((id, _)) = own {
            return Some(id.clone());
        }
        let exact = |name: &&&str| !name.ends_with('*') && query.is_named(name);
        let wild = |name: &&&str| query.is_named(name);
        BUILT_INS
            .iter()
            .find(|built_in| built_in.filenames.iter().find(exact).is_some())
            .or_else(|| {
                BUILT_INS
                    .iter()
                    .find(|built_in| built_in.filenames.iter().find(wild).is_some())
            })
            .map(|built_in| built_in.id.to_owned())
    }

    fn by_extension(&self, query: &Query) -> Option<String> {
        let user = self.user();
        query.suffixes().find_map(|suffix| {
            let own = user.iter().find(|(_, entry)| {
                let extensions = &entry.language.definition().extensions;
                extensions
                    .iter()
                    .any(|extension| extension.eq_ignore_ascii_case(suffix))
            });
            if let Some((id, _)) = own {
                return Some(id.clone());
            }
            let owners: Vec<&BuiltIn> = BUILT_INS
                .iter()
                .filter(|built_in| {
                    built_in
                        .extensions
                        .iter()
                        .any(|extension| extension.eq_ignore_ascii_case(suffix))
                })
                .collect();
            if let [only] = owners[..] {
                return Some(only.id.to_owned());
            }
            owners
                .iter()
                .map(|built_in| Candidate {
                    id: built_in.id,
                    priority: built_in.priority,
                    hinted: query.hints_at(built_in.hints) || query.hints_at(built_in.first_line),
                })
                .max_by_key(|candidate| (candidate.hinted, candidate.priority))
                .map(|candidate| candidate.id.to_owned())
        })
    }

    fn by_first_line(&self, first_line: &str) -> Option<String> {
        let user = self.user();
        let own = user.iter().find(|(_, entry)| {
            let patterns = &entry.language.definition().first_line;
            PatternSet::new(patterns.iter().map(String::as_str), true)
                .ok()
                .flatten()
                .is_some_and(|set| set.is_match(first_line))
        });
        if let Some((id, _)) = own {
            return Some(id.clone());
        }
        let rules = self.0.first_line.get_or_init(|| {
            let (patterns, owners): (Vec<&str>, Vec<usize>) = BUILT_INS
                .iter()
                .enumerate()
                .flat_map(|(index, built_in)| {
                    built_in
                        .first_line
                        .iter()
                        .map(move |pattern| (*pattern, index))
                })
                .unzip();
            FirstLineRules {
                patterns: PatternSet::new(patterns, true).unwrap_or(None),
                owners,
            }
        });
        let found = rules.patterns.as_ref()?.find(first_line, 0)?;
        Some(BUILT_INS[rules.owners[found.which]].id.to_owned())
    }
}

fn read_table(path: &Path) -> Result<Table, SyntaxError> {
    let source = std::fs::read_to_string(path)?;
    LanguageDef::from_toml(&source)?;
    Ok(source.parse()?)
}

fn built_in_table(id: &str) -> Result<Table, SyntaxError> {
    let index = built_in_index(id).ok_or_else(|| SyntaxError::UnknownParent(id.to_owned()))?;
    Ok(BUILT_INS[index].source.parse()?)
}

fn compile_built_in(built_in: &BuiltIn) -> Result<Language, SyntaxError> {
    let table = resolve(built_in.source.parse()?, &built_in_table)?;
    Language::compile(table.try_into()?)
}

fn resolve(
    mut table: Table,
    lookup: &dyn Fn(&str) -> Result<Table, SyntaxError>,
) -> Result<Table, SyntaxError> {
    for _ in 0..MAX_ANCESTORS {
        let Some(parent) = table.get("extends").and_then(toml::Value::as_str) else {
            return Ok(table);
        };
        let parent = lookup(parent)?;
        let next = parent.get("extends").cloned();
        let replaced = [&table, &parent]
            .map(|table| word_values(table, "replace"))
            .concat();
        inherit(&mut table, parent);
        if let Some(next) = next {
            table.insert("extends".into(), next);
            table.insert("replace".into(), replaced.into());
        }
    }
    let name = table
        .get("extends")
        .and_then(toml::Value::as_str)
        .unwrap_or_default();
    Err(SyntaxError::ParentLoop(name.to_owned()))
}
