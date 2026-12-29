use std::path::PathBuf;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileTarget {
    pub path: PathBuf,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Arguments {
    pub files: Vec<FileTarget>,
    pub new_window: bool,
    pub no_session: bool,
    pub read_only: bool,
    pub language: Option<String>,
    pub portable: Option<PathBuf>,
    pub help: bool,
    pub version: bool,
    pub unknown: Vec<String>,
}

pub const OPTIONS: &[(&str, &str)] = &[
    ("--line <n>", "cli.line"),
    ("--column <n>", "cli.column"),
    ("--language <id>", "cli.language"),
    ("--read-only", "cli.read_only"),
    ("--new-window", "cli.new_window"),
    ("--no-session", "cli.no_session"),
    ("--portable <dir>", "cli.portable"),
    ("--version", "cli.version"),
    ("--help", "cli.help"),
];

pub fn parse(arguments: impl IntoIterator<Item = String>) -> Arguments {
    let mut out = Arguments::default();
    let (mut line, mut column) = (None, None);
    let mut arguments = arguments.into_iter();
    let mut literal = false;
    while let Some(argument) = arguments.next() {
        if literal || !argument.starts_with('-') || argument.len() == 1 {
            out.files.push(target(&argument));
            continue;
        }
        let (name, inline) = match argument.split_once('=') {
            Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
            None => (argument.clone(), None),
        };
        let mut value = || inline.clone().or_else(|| arguments.next());
        match name.as_str() {
            "--" => literal = true,
            "--line" | "-l" => line = value().and_then(|v| v.parse().ok()),
            "--column" | "-c" => column = value().and_then(|v| v.parse().ok()),
            "--language" => out.language = value(),
            "--portable" => out.portable = value().map(PathBuf::from),
            "--read-only" => out.read_only = true,
            "--new-window" => out.new_window = true,
            "--no-session" => out.no_session = true,
            "--help" | "-h" => out.help = true,
            "--version" | "-V" => out.version = true,
            _ => out.unknown.push(argument),
        }
    }
    if let Some(first) = out.files.first_mut() {
        first.line = line.or(first.line);
        first.column = column.or(first.column);
    }
    out
}

fn target(argument: &str) -> FileTarget {
    let plain = FileTarget {
        path: PathBuf::from(argument),
        line: None,
        column: None,
    };
    if plain.path.exists() {
        return plain;
    }
    let mut path = argument;
    let mut numbers = Vec::new();
    while numbers.len() < 2
        && let Some((head, tail)) = path.rsplit_once(':')
        && let Ok(number) = tail.parse()
    {
        numbers.insert(0, number);
        path = head;
    }
    if numbers.is_empty() || !PathBuf::from(path).exists() {
        return plain;
    }
    FileTarget {
        path: PathBuf::from(path),
        line: numbers.first().copied(),
        column: numbers.get(1).copied(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(arguments: &[&str]) -> Arguments {
        parse(arguments.iter().map(ToString::to_string))
    }

    #[test]
    fn options_and_files() {
        let parsed = run(&["--line=12", "a.txt", "--read-only", "--", "-odd"]);
        assert_eq!(parsed.files[0].line, Some(12));
        assert_eq!(parsed.files[1].path, PathBuf::from("-odd"));
        assert!(parsed.read_only);
        assert_eq!(run(&["--what"]).unknown, ["--what"]);
    }

    #[test]
    fn positions_in_file_names() {
        let parsed = run(&["Cargo.toml:3:7"]);
        assert_eq!(
            (parsed.files[0].line, parsed.files[0].column),
            (Some(3), Some(7))
        );
        assert_eq!(
            run(&["missing:3"]).files[0].path,
            PathBuf::from("missing:3")
        );
    }
}
