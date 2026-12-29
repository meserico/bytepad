use crate::glob::Glob;
use std::ops::Range;

pub const NAME: &str = ".editorconfig";

pub struct Section {
    pub pattern: String,
    pub pairs: Vec<(String, String)>,
}

#[derive(Default)]
pub struct Config {
    pub root: bool,
    pub sections: Vec<Section>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Rule {
    pub key: String,
    pub value: String,
    pub section: String,
    pub file: usize,
}

pub fn parse(text: &str) -> Config {
    let mut config = Config::default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            if let Some(end) = rest.rfind(']') {
                config.sections.push(Section {
                    pattern: rest[..end].to_owned(),
                    pairs: Vec::new(),
                });
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let end = [" #", " ;", "\t#", "\t;"]
            .iter()
            .filter_map(|mark| value.find(mark))
            .min();
        let key = key.trim().to_lowercase();
        let value = value[..end.unwrap_or(value.len())].trim().to_lowercase();
        match config.sections.last_mut() {
            Some(section) => section.pairs.push((key, value)),
            None if key == "root" => config.root = value == "true",
            None => {}
        }
    }
    config
}

pub struct Folder {
    pub file: String,
    pub relative: String,
}

pub fn folders(path: &str) -> Vec<Folder> {
    let drive = path.as_bytes().get(1) == Some(&b':') && path.as_bytes()[0].is_ascii_alphabetic();
    let windows = path.starts_with("\\\\") || drive;
    let is_separator = |c: char| c == '/' || windows && c == '\\';
    let mut found: Vec<Folder> = path
        .match_indices(is_separator)
        .map(|(at, separator)| Folder {
            file: format!("{}{separator}{NAME}", &path[..at]),
            relative: path[at + 1..].replace(is_separator, "/"),
        })
        .filter(|folder| !folder.relative.is_empty())
        .collect();
    if path.starts_with("\\\\") {
        found.drain(..found.len().min(3));
    }
    found.reverse();
    found
}

pub fn resolve(configs: &[(Config, String)]) -> Vec<Rule> {
    let mut rules: Vec<Rule> = Vec::new();
    for (file, (config, relative)) in configs.iter().enumerate().rev() {
        for section in config
            .sections
            .iter()
            .filter(|s| Glob::new(&s.pattern).matches(relative))
        {
            for (key, value) in &section.pairs {
                rules.retain(|rule| rule.key != *key);
                if value != "unset" {
                    rules.push(Rule {
                        key: key.clone(),
                        value: value.clone(),
                        section: section.pattern.clone(),
                        file,
                    });
                }
            }
        }
    }
    rules.sort_by(|a, b| a.key.cmp(&b.key));
    rules
}

fn value<'a>(rules: &'a [Rule], key: &str) -> Option<&'a str> {
    rules
        .iter()
        .find(|rule| rule.key == key)
        .map(|rule| rule.value.as_str())
}

pub fn indent(rules: &[Rule], current: (usize, bool)) -> Option<(usize, bool)> {
    let number = |key| {
        value(rules, key)
            .and_then(|text| text.parse::<usize>().ok())
            .filter(|n| *n > 0)
    };
    let style = match value(rules, "indent_style") {
        Some("space") => Some(true),
        Some("tab") => Some(false),
        _ => None,
    };
    let (size, tab) = (number("indent_size"), number("tab_width"));
    let spaces = style.unwrap_or(current.1);
    let width = if spaces { size.or(tab) } else { tab.or(size) };
    (style.is_some() || width.is_some()).then(|| (width.unwrap_or(current.0), spaces))
}

pub fn line_ending(rules: &[Rule]) -> Option<&str> {
    value(rules, "end_of_line").filter(|name| ["lf", "crlf", "cr"].contains(name))
}

pub fn encoding(rules: &[Rule], current: &str, text: &str) -> Option<&'static str> {
    let wanted = match value(rules, "charset")? {
        "utf-8" => "utf-8",
        "utf-8-bom" => "utf-8-bom",
        "utf-16le" if current.starts_with("utf-16le") => return None,
        "utf-16be" if current.starts_with("utf-16be") => return None,
        "utf-16le" => "utf-16le-bom",
        "utf-16be" => "utf-16be-bom",
        "latin1" if text.chars().all(|c| c < '\u{80}' || ('\u{a0}'..='\u{ff}').contains(&c)) => "windows-1252",
        _ => return None,
    };
    (wanted != current).then_some(wanted)
}

pub fn needs_cleaning(rules: &[Rule]) -> bool {
    value(rules, "trim_trailing_whitespace") == Some("true")
        || matches!(value(rules, "insert_final_newline"), Some("true" | "false"))
}

pub fn clean(rules: &[Rule], text: &str) -> Vec<(Range<usize>, String)> {
    let trim = value(rules, "trim_trailing_whitespace") == Some("true");
    let blank = [' ', '\t'];
    let mut edits = Vec::new();
    let mut body = text;
    if value(rules, "insert_final_newline") == Some("false") {
        body = body.trim_end_matches(['\n', '\r']);
        while trim && body.trim_end_matches(blank).ends_with(['\n', '\r']) {
            body = body.trim_end_matches(blank).trim_end_matches(['\n', '\r']);
        }
    }
    if trim {
        let mut at = 0;
        for line in body.split_inclusive(['\n', '\r']) {
            let content = line.trim_end_matches(['\n', '\r']);
            let kept = content.trim_end_matches(blank).len();
            if kept < content.len() {
                edits.push((at + kept..at + content.len(), String::new()));
            }
            at += line.len();
        }
    }
    if body.len() < text.len() {
        match edits.last_mut() {
            Some((range, _)) if range.end == body.len() => range.end = text.len(),
            _ => edits.push((body.len()..text.len(), String::new())),
        }
    }
    let kept = edits
        .last()
        .filter(|(range, _)| range.end == text.len())
        .map_or(text.len(), |(range, _)| range.start);
    if value(rules, "insert_final_newline") == Some("true") && kept > 0 && !text[..kept].ends_with(['\n', '\r']) {
        match edits.last_mut() {
            Some((range, new)) if range.end == text.len() => new.push('\n'),
            _ => edits.push((text.len()..text.len(), "\n".into())),
        }
    }
    edits
}

pub fn sample(width: usize, spaces: bool, encoding: &str, ending: &str) -> String {
    let style = if spaces { "space" } else { "tab" };
    let charset = match encoding {
        "utf-8-bom" => "utf-8-bom",
        "windows-1252" => "latin1",
        name if name.starts_with("utf-16le") => "utf-16le",
        name if name.starts_with("utf-16be") => "utf-16be",
        _ => "utf-8",
    };
    format!(
        "root = true\n\n[*]\nindent_style = {style}\nindent_size = {width}\ntab_width = {width}\n\
         end_of_line = {ending}\ncharset = {charset}\ntrim_trailing_whitespace = true\n\
         insert_final_newline = true\n\n[*.md]\ntrim_trailing_whitespace = false\n\n[Makefile]\nindent_style = tab\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(text: &str) -> Vec<Rule> {
        resolve(&[(parse(text), "src/a.rs".into())])
    }

    fn cleaned(config: &str, text: &str) -> String {
        let mut out = text.to_owned();
        for (range, new) in clean(&rules(&format!("[*]\n{config}")), text).into_iter().rev() {
            out.replace_range(range, &new);
        }
        out
    }

    #[test]
    fn folders_on_every_system() {
        let list =
            |path: &str| -> Vec<(String, String)> { folders(path).into_iter().map(|f| (f.file, f.relative)).collect() };
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            list("/a/b/c.rs"),
            [
                pair("/a/b/.editorconfig", "c.rs"),
                pair("/a/.editorconfig", "b/c.rs"),
                pair("/.editorconfig", "a/b/c.rs")
            ]
        );
        assert_eq!(
            list(r"C:\a\b.rs"),
            [pair(r"C:\a\.editorconfig", "b.rs"), pair(r"C:\.editorconfig", "a/b.rs")]
        );
        assert_eq!(list(r"\\?\C:\a.rs"), [pair(r"\\?\C:\.editorconfig", "a.rs")]);
        assert_eq!(
            list(r"\\server\share\a.rs").last(),
            Some(&pair(r"\\server\share\.editorconfig", "a.rs"))
        );
        assert_eq!(list(r"/a\b.rs"), [pair("/.editorconfig", r"a\b.rs")]);
        assert!(list("a.rs").is_empty() && list("").is_empty());
    }

    #[test]
    fn nearest_file_and_last_section_win() {
        let near = parse("[*]\nindent_size = 2\nmax_line_length = 80\n[*.rs]\nINDENT_SIZE=3 ; note\ncharset=unset\n");
        let far = parse("\u{feff}root = true\n# note\n[*]\nindent_style = Tab\nindent_size = 8\ncharset = latin1\n");
        assert!(far.root && !near.root);
        let found = resolve(&[(near, "a.rs".into()), (far, "src/a.rs".into())]);
        let texts: Vec<String> = found
            .iter()
            .map(|r| format!("{}={}@{}{}", r.key, r.value, r.file, r.section))
            .collect();
        assert_eq!(
            texts,
            ["indent_size=3@0*.rs", "indent_style=tab@1*", "max_line_length=80@0*"]
        );
        assert_eq!(indent(&found, (4, true)), Some((3, false)));
    }

    #[test]
    fn indentation() {
        let get = |text: &str| indent(&rules(&format!("[*]\n{text}")), (4, true));
        assert_eq!(get("indent_style=tab\ntab_width=8\nindent_size=tab"), Some((8, false)));
        assert_eq!(get("indent_style=space\nindent_size=2"), Some((2, true)));
        assert_eq!(get("indent_size=x"), None);
        assert_eq!(get("indent_style=tab"), Some((4, false)));
        assert_eq!(get("indent_style=space\nindent_size=tab\ntab_width=3"), Some((3, true)));
    }

    #[test]
    fn cleaning_before_saving() {
        let trim = "trim_trailing_whitespace=true";
        assert_eq!(cleaned(trim, "a  \r\n\t\r\nb "), "a\r\n\r\nb");
        let both = "trim_trailing_whitespace=true\ninsert_final_newline=true";
        assert_eq!(cleaned(both, "a\nb  "), "a\nb\n");
        assert_eq!(cleaned(both, "a\n  "), "a\n");
        assert_eq!(cleaned(both, "   "), "");
        assert_eq!(cleaned(both, ""), "");
        assert_eq!(cleaned("insert_final_newline=true", "a "), "a \n");
        assert_eq!(cleaned("insert_final_newline=false", "a\n\n"), "a");
        assert_eq!(
            cleaned("trim_trailing_whitespace=true\ninsert_final_newline=false", "a \n \n\n"),
            "a"
        );
        assert_eq!(cleaned("max_line_length=80", "a "), "a ");
    }

    #[test]
    fn encodings() {
        let latin = rules("[*]\ncharset=latin1");
        assert_eq!(encoding(&latin, "utf-8", "caffè"), Some("windows-1252"));
        assert_eq!(encoding(&latin, "utf-8", "日"), None);
        assert_eq!(encoding(&rules("[*]\ncharset=utf-8"), "utf-8", ""), None);
        assert_eq!(encoding(&rules("[*]\ncharset=utf-16le"), "utf-16le", ""), None);
        let own = parse(&sample(2, false, "utf-8", "lf"));
        assert!(own.root && own.sections.len() == 3);
    }
}
