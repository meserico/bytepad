mod editing;
mod structured;
mod writing;

use crate::{
    app::App,
    command::Command,
    interface_tests::{Scratch, app, content, open, run},
};
use bytepad_core::document::Pane;
use bytepad_plugin::{Event, Value, Widget};
use egui_kittest::{Harness, kittest::Queryable};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process,
    sync::LazyLock,
};

pub static MODULES: LazyLock<PathBuf> = LazyLock::new(|| {
    let output = root().join("target/plugins");
    let mut build = process::Command::new(env!("CARGO"));
    build.args([
        "build",
        "--quiet",
        "--profile",
        "plugin",
        "--target",
        "wasm32-unknown-unknown",
        "--target-dir",
    ]);
    build.arg(&output).current_dir(root());
    let only = std::env::var("PLUGIN_ONLY").unwrap_or_default();
    for name in names() {
        if only.is_empty() || only.split(',').any(|wanted| wanted == name) {
            build.args(["-p", &name]);
        }
    }
    assert!(
        build.status().unwrap().success(),
        "install the wasm32-unknown-unknown target"
    );
    output.join("wasm32-unknown-unknown/plugin")
});

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn names() -> Vec<String> {
    let folders = fs::read_dir(root().join("plugins")).unwrap().flatten();
    let plugins = folders.filter(|entry| entry.path().join("plugin.toml").is_file());
    let mut names: Vec<String> = plugins.map(|entry| entry.file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

pub struct Bench {
    pub harness: Harness<'static, Option<App>>,
    pub scratch: Scratch,
    plugin: String,
}

impl Bench {
    pub fn new(plugin: &str, files: &[(&str, &str)]) -> Self {
        let scratch = Scratch::new();
        let folder = scratch.0.join("profile/plugins").join(plugin);
        fs::create_dir_all(folder.join("locales")).unwrap();
        let module = format!("{}.wasm", plugin.replace('-', "_"));
        fs::copy(MODULES.join(&module), folder.join(&module)).unwrap();
        fs::copy(
            root().join("plugins").join(plugin).join("plugin.toml"),
            folder.join("plugin.toml"),
        )
        .unwrap();
        let english = fs::read_to_string(root().join("plugins/locales/en.lang")).unwrap();
        let prefix = format!("{plugin}.");
        let own: Vec<&str> = english.lines().filter_map(|line| line.strip_prefix(&prefix)).collect();
        fs::write(folder.join("locales/en.lang"), own.join("\n")).unwrap();
        let paths: Vec<PathBuf> = files.iter().map(|(name, text)| scratch.file(name, text)).collect();
        let harness = open(&scratch, &paths, false);
        Self {
            harness,
            scratch,
            plugin: plugin.to_owned(),
        }
    }

    pub fn app(&mut self) -> &mut App {
        app(&mut self.harness)
    }

    pub fn text(&mut self) -> String {
        content(&mut self.harness)
    }

    pub fn select(&mut self, anchor: usize, head: usize) -> &mut Self {
        self.app().edit(|doc, pane| doc.select(pane, anchor, head));
        self
    }

    pub fn run(&mut self, command: &str) -> &mut Self {
        let command = Command::Plugin {
            plugin: self.plugin.clone(),
            command: command.into(),
        };
        run(&mut self.harness, command);
        self
    }

    pub fn submit(&mut self, changes: &[(&str, Value)]) -> &mut Self {
        let dialog = self.app().dialogs.plugin.take().expect("a dialog is open");
        let mut values: HashMap<String, Value> = crate::ui::widgets::values(&dialog.widgets).into_iter().collect();
        for (id, value) in changes {
            assert!(
                values.insert((*id).into(), value.clone()).is_some(),
                "no field named {id}"
            );
        }
        let plugin = self.plugin.clone();
        let event = Event::Dialog {
            dialog: dialog.id,
            values: values.into_iter().collect(),
        };
        self.app().send_to_plugin(&plugin, event);
        self.harness.run_steps(2);
        self
    }

    pub fn panel(&mut self, widget: &str, value: Value) -> &mut Self {
        let panel = self.app().plugins.panels[0].id.clone();
        let plugin = self.plugin.clone();
        let event = Event::Panel {
            panel,
            widget: widget.into(),
            value,
        };
        self.app().send_to_plugin(&plugin, event);
        self.harness.run_steps(2);
        self
    }

    pub fn shown(&mut self) -> String {
        format!("{:?}", self.app().plugins.panels.first().map(|panel| &panel.widgets))
    }

    pub fn errors(&mut self) -> Vec<String> {
        let toasts = &self.app().toasts;
        toasts
            .iter()
            .filter(|t| t.tone == crate::app::Tone::Error)
            .map(|t| t.text.clone())
            .collect()
    }

    pub fn settle(&mut self) -> &mut Self {
        self.harness.run_steps(2);
        std::thread::sleep(std::time::Duration::from_millis(170));
        self.harness.run_steps(3);
        self
    }
}

#[test]
fn compare_aligns_two_documents() {
    let mut bench = Bench::new(
        "compare",
        &[("a.txt", "one\ntwo\nthree\n"), ("b.txt", "zero\none\n2\nthree\n")],
    );
    bench
        .run("compare")
        .submit(&[("left", Value::Selected(0)), ("right", Value::Selected(1))]);
    assert_eq!(bench.errors(), Vec::<String>::new());
    assert!(bench.app().is_split());
    let ids = Pane::ALL.map(|pane| bench.app().panes[pane as usize].current().unwrap());
    let left = &bench.app().docs[&ids[0]];
    assert_eq!((left.lead(), left.map(Pane::Main).row_of(2)), (1, 3));
    let right = &bench.app().docs[&ids[1]];
    assert_eq!((right.lead(), right.map(Pane::Second).row_of(3)), (0, 3));
    assert_eq!(bench.app().plugins.status.values().next().unwrap(), "Differences: 2");
    bench.run("clear");
    assert!(!bench.app().docs[&ids[0]].is_aligned());
}

#[test]
fn regular_expressions_are_tested_and_replaced() {
    let mut bench = Bench::new("regex-tester", &[("a.txt", "k1=v1\nk2=v2\n")]);
    bench.run("test").panel("pattern", Value::Text(r"(\w+)=(\w+)".into()));
    assert!(bench.shown().contains("Matches: 2"), "{}", bench.shown());
    bench
        .panel("replacement", Value::Text("$2:$1".into()))
        .panel("replace", Value::Clicked);
    assert_eq!(bench.text(), "v1:k1\nv2:k2\n");
    bench.panel("pattern", Value::Text("(".into()));
    assert_eq!(bench.errors(), Vec::<String>::new());
}

#[test]
fn panels_do_not_widen_by_themselves() {
    let mut bench = Bench::new("compare", &[("a.txt", "")]);
    let long = "a rather long label that does not fit in a narrow panel at all";
    let button = |id: &str| Widget::Button {
        id: id.into(),
        label: "Another button".into(),
    };
    let widgets = vec![
        Widget::Choice {
            id: "a".into(),
            label: long.into(),
            options: vec![long.into()],
            selected: 0,
        },
        Widget::Row((0..6).map(|n| button(&n.to_string())).collect()),
        Widget::Checkbox {
            id: "b".into(),
            label: long.into(),
            value: true,
        },
        Widget::Table {
            id: "c".into(),
            columns: vec![long.into(); 4],
            rows: vec![vec![long.into(); 4]; 3],
        },
        Widget::TextArea {
            id: "d".into(),
            label: long.into(),
            value: long.repeat(4),
        },
        Widget::Heading(long.into()),
        Widget::Code(long.replace(' ', "_")),
    ];
    let app = bench.app();
    app.settings.panel = Some(crate::settings::Panel::Plugins);
    app.settings.panel_width = 240.0;
    app.plugins.panels.push(crate::plugins::PluginPanel {
        plugin: "compare".into(),
        id: "p".into(),
        title: "Panel".into(),
        widgets,
    });
    bench.harness.run_steps(12);
    assert!(
        bench.app().settings.panel_width <= 260.0,
        "{}",
        bench.app().settings.panel_width
    );
}

#[test]
fn every_plugin_has_complete_texts() {
    let locales = root().join("plugins/locales");
    let read = |code: &str| -> HashMap<String, String> {
        let source = fs::read_to_string(locales.join(format!("{code}.lang"))).unwrap_or_else(|_| panic!("{code}"));
        let pairs = source
            .lines()
            .map(|line| line.split_once(" = ").unwrap_or_else(|| panic!("{code}: {line}")));
        pairs.map(|(key, text)| (key.to_owned(), text.to_owned())).collect()
    };
    let english = read("en");
    let used = regex::Regex::new(r#"(?:\.tr|\.tr_with|\.error)\(\s*"([a-z0-9_.-]+)""#).unwrap();
    for name in names() {
        let folder = root().join("plugins").join(&name);
        let manifest = bytepad_plugin_runtime::Manifest::load(&folder).unwrap();
        assert_eq!(manifest.id, name);
        let mut keys = vec!["name".to_owned(), "description".to_owned()];
        keys.extend(manifest.commands.iter().map(|c| format!("cmd.{}", c.id)));
        for file in fs::read_dir(folder.join("src")).unwrap().flatten() {
            let source = fs::read_to_string(file.path()).unwrap();
            keys.extend(used.captures_iter(&source).map(|found| found[1].to_owned()));
        }
        for key in keys {
            assert!(english.contains_key(&format!("{name}.{key}")), "{name}.{key}");
        }
    }
    let holes = regex::Regex::new(r"\{\w+\}").unwrap();
    let holes = |text: &str| {
        let mut found: Vec<String> = holes.find_iter(text).map(|m| m.as_str().to_owned()).collect();
        found.sort();
        found
    };
    for locale in bytepad_i18n::LOCALES {
        let texts = read(locale.code);
        assert_eq!(texts.len(), english.len(), "{}", locale.code);
        for (key, text) in &english {
            let translated = texts.get(key).unwrap_or_else(|| panic!("{} {key}", locale.code));
            assert_eq!(holes(text), holes(translated), "{} {key}", locale.code);
        }
    }
}

#[test]
fn shortcuts_of_plugins_do_not_collide() {
    let mut taken: HashMap<String, String> = crate::command::Action::ALL
        .iter()
        .filter_map(|action| Some((action.default_shortcut()?.label(), action.id().to_owned())))
        .collect();
    for name in names() {
        let manifest = bytepad_plugin_runtime::Manifest::load(&root().join("plugins").join(&name)).unwrap();
        for command in manifest.commands {
            if let Some(shortcut) = &command.shortcut {
                let label = crate::shortcut::Shortcut::parse(shortcut).expect(shortcut).label();
                let other = taken.insert(label, format!("{name}/{}", command.id));
                assert_eq!(other, None, "{shortcut} in {name}");
            }
        }
    }
}
