#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Family {
    C,
    Web,
    Rust,
    Go,
    Python,
    Java,
    Php,
    Ruby,
    CSharp,
    Swift,
    Dart,
}

const SIBLINGS: [&str; 13] = [
    "src",
    "source",
    "sources",
    "lib",
    "app",
    "include",
    "inc",
    "headers",
    "test",
    "tests",
    "__tests__",
    "spec",
    "main",
];
const MARKERS: [&str; 10] = [
    ".test",
    ".spec",
    ".module",
    ".stories",
    ".d",
    "_test",
    "_spec",
    "-test",
    "-spec",
    "_unittest",
];
const SUFFIXES: [&str; 4] = ["Tests", "Test", "Spec", "IT"];

fn family(extension: &str) -> Option<Family> {
    Some(match extension.to_ascii_lowercase().as_str() {
        "c" | "cc" | "cpp" | "cxx" | "c++" | "h" | "hh" | "hpp" | "hxx" | "h++" | "inl" | "ipp" | "tpp" | "m"
        | "mm" | "cu" => Family::C,
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "mts" | "cts" | "css" | "scss" | "sass" | "less" | "styl"
        | "html" | "htm" | "vue" | "svelte" | "astro" => Family::Web,
        "rs" => Family::Rust,
        "go" => Family::Go,
        "py" | "pyi" => Family::Python,
        "java" | "kt" | "kts" | "scala" | "groovy" => Family::Java,
        "php" => Family::Php,
        "rb" => Family::Ruby,
        "cs" => Family::CSharp,
        "swift" => Family::Swift,
        "dart" => Family::Dart,
        _ => return None,
    })
}

fn describe(name: &str) -> Option<(Family, &str, &str)> {
    let (mut stem, extension) = name.rsplit_once('.')?;
    let family = family(extension)?;
    while let Some(shorter) = MARKERS.iter().find_map(|marker| stem.strip_suffix(marker)) {
        if shorter.is_empty() {
            break;
        }
        stem = shorter;
    }
    if matches!(family, Family::Python | Family::C | Family::Ruby)
        && let Some(shorter) = stem.strip_prefix("test_").filter(|rest| !rest.is_empty())
    {
        stem = shorter;
    }
    if matches!(
        family,
        Family::Java | Family::Php | Family::CSharp | Family::Swift | Family::C
    ) {
        let shorter = SUFFIXES.iter().find_map(|suffix| stem.strip_suffix(suffix));
        stem = shorter.filter(|rest| !rest.is_empty()).unwrap_or(stem);
    }
    Some((family, stem, extension))
}

pub fn separator(path: &str) -> char {
    if path.contains('\\') && !path.contains('/') {
        '\\'
    } else {
        '/'
    }
}

fn push(folders: &mut Vec<String>, folder: String) {
    if !folders.contains(&folder) {
        folders.push(folder);
    }
}

pub fn folders(path: &str) -> Vec<String> {
    let slash = separator(path);
    let parts: Vec<&str> = path.split(slash).collect();
    let Some((name, parents)) = parts.split_last() else {
        return Vec::new();
    };
    let join = |parts: &[&str]| parts.join(&slash.to_string());
    let mut found = vec![join(parents)];
    let stem = describe(name).map_or("", |(_, stem, _)| stem);
    let children = SIBLINGS.iter().copied().chain((!stem.is_empty()).then_some(stem));
    children.for_each(|child| push(&mut found, format!("{}{slash}{child}", join(parents))));
    for depth in (1..parents.len()).rev().take(8) {
        let above = &parents[..depth];
        let below = &parents[depth + 1..];
        let project = above.last().map_or("", |name| name);
        let package = project.replace('-', "_");
        if !SIBLINGS.contains(&parents[depth]) && parents[depth] != package {
            continue;
        }
        push(&mut found, join(&[above, below].concat()));
        for other in SIBLINGS.iter().filter(|other| **other != parents[depth]) {
            push(&mut found, join(&[above, &[*other], below].concat()));
            push(&mut found, join(&[above, &[*other]].concat()));
            for name in [project, &package] {
                push(&mut found, join(&[above, &[*other, name], below].concat()));
            }
        }
        push(&mut found, join(&[above, &[package.as_str()], below].concat()));
        push(&mut found, join(above));
        if below.first().is_some_and(|name| *name == project || *name == package) {
            for other in SIBLINGS {
                push(&mut found, join(&[above, &[other], &below[1..]].concat()));
            }
        }
    }
    let beside = parents.len().saturating_sub(1);
    if beside > 0 {
        push(&mut found, join(&parents[..beside]));
        for other in SIBLINGS {
            push(&mut found, join(&[&parents[..beside], &[other]].concat()));
            push(
                &mut found,
                join(&[&parents[..beside], &[other, parents[beside]]].concat()),
            );
        }
    }
    found
}

pub fn matches(path: &str, folder: &str, name: &str) -> bool {
    let slash = separator(path);
    let own = path.rsplit(slash).next().unwrap_or(path);
    let parent = path[..path.len() - own.len()].trim_end_matches(slash);
    let (Some((family, stem, _)), Some((other_family, other_stem, _))) = (describe(own), describe(name)) else {
        return false;
    };
    if family != other_family || folder == parent && name == own {
        return false;
    }
    if family == Family::Rust && matches!(own, "tests.rs" | "test.rs") {
        let module = parent.rsplit(slash).next().unwrap_or(parent);
        let above = parent[..parent.len() - module.len()].trim_end_matches(slash);
        return name.strip_suffix(".rs") == Some(module) && folder == above
            || matches!(name, "mod.rs" | "lib.rs" | "main.rs") && folder == parent;
    }
    if family == Family::Rust && matches!(name, "tests.rs" | "test.rs") {
        let module = folder.rsplit(slash).next().unwrap_or(folder);
        let hosts = matches!(own, "mod.rs" | "lib.rs" | "main.rs") && folder == parent;
        return hosts || module == stem && folder.len() == parent.len() + 1 + module.len();
    }
    stem == other_stem
}

fn rank(path: &str, candidate: &str) -> (bool, usize) {
    let slash = separator(path);
    let kind = |path: &str| {
        let name = path.rsplit(slash).next().unwrap_or(path);
        describe(name).map_or((false, String::new()), |(_, stem, extension)| {
            (name.len() > stem.len() + 1 + extension.len(), extension.to_owned())
        })
    };
    let shared = path
        .split(slash)
        .zip(candidate.split(slash))
        .take_while(|(a, b)| a == b)
        .count();
    let (own, other) = (kind(path), kind(candidate));
    (
        own.0 == other.0 && own.1 == other.1 || other.0 && !own.0,
        usize::MAX - shared,
    )
}

pub fn sort(path: &str, found: &mut [String]) {
    found.sort_by_cached_key(|candidate| (rank(path, candidate), candidate.clone()));
}

pub fn relative<'a>(path: &str, candidate: &'a str) -> &'a str {
    let slash = separator(path);
    let same = path
        .char_indices()
        .zip(candidate.chars())
        .take_while(|((_, a), b)| a == b);
    let shared = same
        .filter(|((_, c), _)| *c == slash)
        .last()
        .map_or(0, |((at, _), _)| at + 1);
    candidate.get(shared..).unwrap_or(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finds(path: &str, other: &str) -> bool {
        let (folder, name) = other.rsplit_once(separator(other)).unwrap();
        folders(path).iter().any(|known| known == folder) && matches(path, folder, name)
    }

    #[test]
    fn links_both_ways() {
        for (a, b) in [
            ("/p/a.cpp", "/p/a.h"),
            ("/p/src/x/a.cc", "/p/include/x/a.hpp"),
            ("/p/src/a.c", "/p/include/p/a.h"),
            ("/p/src/a.cpp", "/p/tests/a_test.cpp"),
            ("/p/a.component.ts", "/p/a.component.html"),
            ("/p/a.component.scss", "/p/a.component.spec.ts"),
            ("/p/Button.tsx", "/p/Button.module.css"),
            ("/p/Button.tsx", "/p/__tests__/Button.test.tsx"),
            ("/p/src/a.rs", "/p/tests/a.rs"),
            ("/p/src/a.rs", "/p/src/a/tests.rs"),
            ("/p/src/lib.rs", "/p/src/tests.rs"),
            ("/p/a.go", "/p/a_test.go"),
            ("/p/my-app/my_app/x/a.py", "/p/my-app/tests/x/test_a.py"),
            ("/p/a.py", "/p/tests/test_a.py"),
            ("/p/src/main/java/x/A.java", "/p/src/test/java/x/ATest.java"),
            ("C:\\p\\src\\a.cpp", "C:\\p\\include\\a.h"),
            ("/p/src/è.c", "/p/include/è.h"),
        ] {
            assert!(finds(a, b), "{a} -> {b}");
            assert!(finds(b, a), "{b} -> {a}");
        }
    }

    #[test]
    fn leaves_others_alone() {
        for (a, b) in [
            ("/p/a.cpp", "/p/a.cpp"),
            ("/p/a.cpp", "/p/ab.h"),
            ("/p/a.rs", "/p/a.py"),
            ("/p/a.txt", "/p/a.md"),
        ] {
            assert!(!finds(a, b), "{a} -> {b}");
        }
        for path in ["", "a", "/", "a.c", ".c", "/test_.py", "\\"] {
            folders(path);
            matches(path, "", "a.c");
        }
    }

    #[test]
    fn orders_and_shortens() {
        let mut found = vec!["/p/tests/a_test.cpp".to_owned(), "/p/src/a.h".to_owned()];
        sort("/p/src/a.cpp", &mut found);
        assert_eq!(found[0], "/p/src/a.h");
        assert_eq!(relative("/p/src/a.cpp", &found[1]), "tests/a_test.cpp");
    }
}
