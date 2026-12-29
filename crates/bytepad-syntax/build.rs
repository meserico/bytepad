use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn words(table: &toml::Table, key: &str) -> Vec<String> {
    match table.get(key) {
        Some(toml::Value::String(text)) => text.split_whitespace().map(str::to_owned).collect(),
        Some(toml::Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn describe(path: &Path, table: &toml::Table) -> String {
    let text = |key: &str| {
        table
            .get(key)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
    };
    let priority = table
        .get("priority")
        .and_then(toml::Value::as_integer)
        .unwrap_or(0);
    format!(
        "BuiltIn {{ id: {:?}, name: {:?}, extensions: &{:?}, filenames: &{:?}, first_line: &{:?}, hints: &{:?}, priority: {priority}, source: include_str!({:?}) }},\n",
        text("id"),
        text("name"),
        words(table, "extensions"),
        words(table, "filenames"),
        words(table, "first_line"),
        words(table, "hints"),
        path,
    )
}

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("languages");
    println!("cargo::rerun-if-changed={}", root.display());
    let mut entries: Vec<(String, String)> = fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "toml")
        })
        .map(|path| {
            println!("cargo::rerun-if-changed={}", path.display());
            let source = fs::read_to_string(&path).unwrap();
            let table: toml::Table = source
                .parse()
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let id = table["id"].as_str().unwrap().to_owned();
            assert_eq!(
                Some(id.as_str()),
                path.file_stem().and_then(|stem| stem.to_str())
            );
            (id, describe(&path, &table))
        })
        .collect();
    entries.sort();
    let mut output = String::from("static BUILT_INS: &[BuiltIn] = &[\n");
    for (_, entry) in &entries {
        write!(output, "{entry}").unwrap();
    }
    output.push_str("];\n");
    let target = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("built_ins.rs");
    fs::write(target, output).unwrap();
}
