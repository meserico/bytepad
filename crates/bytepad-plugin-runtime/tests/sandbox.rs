use bytepad_plugin::{Event, Permission, Request, Response};
use bytepad_plugin_runtime::{Host, Limits, Manifest, PluginRegistry, Root, RunError, install};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

#[derive(Default)]
struct Recorder(Vec<Request>);

impl Host for Recorder {
    fn answer(&mut self, _: &str, request: Request) -> Response {
        self.0.push(request);
        Response::Done
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "bytepad-plugins-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn plugin(&self, id: &str, extra: &str, wat: &str) {
        let folder = self.0.join(id);
        fs::create_dir_all(&folder).unwrap();
        let manifest = format!("id = \"{id}\"\nname = \"{id}\"\nversion = \"1\"\napi = 1\n{extra}\n");
        fs::write(folder.join("plugin.toml"), manifest).unwrap();
        fs::write(folder.join("plugin.wasm"), wat::parse_str(wat).unwrap()).unwrap();
    }

    fn registry(&self) -> PluginRegistry {
        let limits = Limits {
            fuel: 20_000_000,
            command_fuel: 20_000_000,
            memory: 4 * 1024 * 1024,
            message: 1024 * 1024,
        };
        let root = Root {
            path: &self.0,
            builtin: false,
            enabled: &|_| true,
        };
        PluginRegistry::with_limits(&[root], "it", limits)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn module(event: &str) -> String {
    format!(
        r#"(module
            (import "bytepad" "request" (func $request (param i32 i32) (result i64)))
            (memory (export "memory") 2)
            (global $next (mut i32) (i32.const 4096))
            (data (i32.const 0) "{{\"notify\":{{\"text\":\"hi\",\"tone\":\"info\"}}}}")
            (data (i32.const 100) "\"read_clipboard\"")
            (func (export "bytepad_alloc") (param $len i32) (result i32)
                (global.get $next)
                (global.set $next (i32.add (global.get $next) (local.get $len))))
            (func (export "bytepad_event") (param i32 i32) (result i64) {event}))"#
    )
}

fn command() -> Event {
    Event::Command { id: "x".into() }
}

#[test]
fn requests_reach_the_host_and_errors_come_back() {
    let scratch = Scratch::new();
    scratch.plugin(
        "hello",
        "",
        &module("(drop (call $request (i32.const 0) (i32.const 38))) (i64.const 0)"),
    );
    let mut host = Recorder::default();
    let mut registry = scratch.registry();
    assert!(!registry.get("hello").unwrap().is_running());
    registry.send("hello", &command(), &mut host).unwrap();
    assert!(matches!(&host.0[..], [Request::Notify { text, .. }] if text == "hi"));
    assert!(registry.get("hello").unwrap().is_running());
}

#[test]
fn endless_loops_are_stopped() {
    let scratch = Scratch::new();
    scratch.plugin("stuck", "", &module("(loop $again (br $again)) (i64.const 0)"));
    let mut registry = scratch.registry();
    let failure = registry
        .send("stuck", &command(), &mut Recorder::default())
        .unwrap_err();
    assert!(matches!(failure.error, RunError::OutOfFuel));
    assert!(!registry.get("stuck").unwrap().is_active());
}

#[test]
fn hostile_modules_cannot_escape() {
    let cases = [
        ("outside", "(call $request (i32.const 2000000000) (i32.const 100))"),
        ("overflow", "(call $request (i32.const -1) (i32.const -1))"),
        ("trap", "unreachable"),
        ("result", "(i64.const -1)"),
        (
            "recursion",
            "(call $request (i32.const 0) (i32.const 0)) (drop) unreachable",
        ),
    ];
    for (name, body) in cases {
        let scratch = Scratch::new();
        scratch.plugin(name, "", &module(body));
        let mut registry = scratch.registry();
        let outcome = registry.send(name, &command(), &mut Recorder::default());
        assert!(outcome.is_err_and(|f| f.error.is_fatal()), "{name}");
    }
}

#[test]
fn memory_is_limited() {
    let scratch = Scratch::new();
    let body = "(if (result i64) (i32.eq (memory.grow (i32.const 1000)) (i32.const -1)) (then (i64.const 0)) (else unreachable))";
    scratch.plugin("greedy", "", &module(body));
    scratch
        .registry()
        .send("greedy", &command(), &mut Recorder::default())
        .unwrap();
}

#[test]
fn permissions_are_enforced() {
    let body = "(drop (call $request (i32.const 100) (i32.const 16))) (i64.const 0)";
    for (extra, reached) in [("", 0), ("permissions = [\"clipboard\"]", 1)] {
        let scratch = Scratch::new();
        scratch.plugin("clip", extra, &module(body));
        let mut host = Recorder::default();
        scratch.registry().send("clip", &command(), &mut host).unwrap();
        assert_eq!(host.0.len(), reached);
    }
    assert_eq!(Request::OpenFile(String::new()).permission(), Some(Permission::Files));
}

#[test]
fn only_subscribed_plugins_wake_up() {
    let scratch = Scratch::new();
    scratch.plugin("awake", "events = [\"theme_changed\"]", &module("(i64.const 0)"));
    scratch.plugin("asleep", "", &module("unreachable"));
    let mut registry = scratch.registry();
    let failures = registry.broadcast(&Event::ThemeChanged { dark: true }, &mut Recorder::default());
    assert!(failures.is_empty());
    assert!(registry.get("awake").unwrap().is_running());
    assert!(!registry.get("asleep").unwrap().is_running());
}

#[test]
fn manifests_are_validated() {
    let base = "id = \"a\"\nname = \"A\"\nversion = \"1\"\n";
    assert!(Manifest::parse(&format!("{base}api = 1")).is_ok());
    assert!(Manifest::parse(&format!("{base}api = 99")).is_err());
    assert!(Manifest::parse(&format!("{base}api = 1\nmodule = \"../x.wasm\"")).is_err());
    assert!(Manifest::parse("id = \"../a\"\nname = \"A\"\nversion = \"1\"\napi = 1").is_err());
}

#[test]
fn installation_checks_the_module() {
    let source = Scratch::new();
    source.plugin("good", "", &module("(i64.const 0)"));
    source.plugin("bad", "", "(module)");
    let target = Scratch::new();
    let file = |id: &str| source.0.join(id).join("plugin.toml");
    install(&file("good"), &target.0).unwrap();
    assert!(install(&file("bad"), &target.0).is_err());
    let found = |path: &Path| path.join("plugin.wasm").is_file();
    assert!(found(&target.0.join("good")) && !found(&target.0.join("bad")));
}

#[test]
fn texts_follow_the_locale_and_fall_back_to_english() {
    let scratch = Scratch::new();
    scratch.plugin("speaker", "[[commands]]\nid = \"go\"", &module("(i64.const 0)"));
    let locales = scratch.0.join("locales");
    fs::create_dir_all(&locales).unwrap();
    fs::write(
        locales.join("en.lang"),
        "speaker.name = Speaker\nspeaker.cmd.go = Go\nother.name = Wrong\n",
    )
    .unwrap();
    fs::write(locales.join("it.lang"), "speaker.name = Oratore\n").unwrap();
    let registry = scratch.registry();
    let entry = registry.get("speaker").unwrap();
    assert_eq!(entry.name(), "Oratore");
    assert_eq!(entry.command_title(&entry.manifest.commands[0], "it"), "Go");
}
