#![cfg(windows)]

#[path = "../../bytepad-plugin-api/tests/support/mod.rs"]
mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use bytepad_plugin_api::pe::Machine;
use bytepad_plugin_api::{
    BufferId, CommandId, EditorNotification, HostConfig, LoadFailure, PluginClient, PluginEvent,
    TextPort, ViewId,
};
use support::FakeEditor;

const TIMEOUT: Duration = Duration::from_secs(30);

fn sample_library() -> PathBuf {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sample");
    let built = Command::new(env!("CARGO"))
        .args(["build", "-p", "bytepad-plugin-sample", "--target-dir"])
        .arg(&target)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .unwrap();
    assert!(built.success());
    let library = Path::new("debug").join("bytepad_plugin_sample.dll");
    let nested = fs::read_dir(&target)
        .unwrap()
        .flatten()
        .map(|entry| entry.path().join(&library));
    [target.join(&library)]
        .into_iter()
        .chain(nested)
        .find(|path| path.is_file())
        .unwrap()
}

fn install(root: &Path, name: &str, contents: &[u8]) {
    let folder = root.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(format!("{name}.dll")), contents).unwrap();
}

fn foreign_image() -> Vec<u8> {
    let mut bytes = vec![0u8; 256];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[60] = 64;
    bytes[64..68].copy_from_slice(b"PE\0\0");
    bytes[68..70].copy_from_slice(&0x0200u16.to_le_bytes());
    bytes
}

struct Session {
    client: PluginClient,
    editor: FakeEditor,
}

impl Session {
    fn wait(&mut self, done: impl Fn(&PluginEvent) -> bool) -> Vec<PluginEvent> {
        let deadline = Instant::now() + TIMEOUT;
        let mut events = Vec::new();
        while !events.iter().any(&done) {
            assert!(Instant::now() < deadline, "timed out with {events:?}");
            assert!(self.client.is_alive(), "host died with {events:?}");
            events.extend(self.client.poll(&mut self.editor, Duration::from_millis(8)));
            std::thread::sleep(Duration::from_millis(1));
        }
        events
    }

    fn run(&mut self, name: &str) -> Vec<PluginEvent> {
        let id = self.command(name);
        self.client.run_command(id);
        self.wait(|event| *event == PluginEvent::CommandFinished { id })
    }

    fn command(&self, name: &str) -> CommandId {
        let commands = &self.client.plugins()[0].commands;
        commands
            .iter()
            .find(|command| command.name == name)
            .unwrap()
            .id
    }

    fn set_text(&mut self, text: &str) {
        let end = self.editor.length(ViewId::Main);
        self.editor.replace(ViewId::Main, 0..end, text);
        self.client.notify(EditorNotification::Modified {
            view: ViewId::Main,
            position: 0,
            inserted: text.to_owned(),
            deleted: String::new(),
            line: 0,
            origin: Default::default(),
        });
    }

    fn text(&self) -> &str {
        &self.editor.doc().text
    }
}

#[test]
fn a_binary_plugin_drives_the_editor() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugins");
    let _ = fs::remove_dir_all(&root);
    install(&root, "Sample", &fs::read(sample_library()).unwrap());
    install(&root, "Foreign", &foreign_image());
    install(&root, "Text", b"not a library");
    install(&root, "Skipped", b"not a library");

    let config = HostConfig {
        host: env!("CARGO_BIN_EXE_bytepad-plugin-host").into(),
        plugins_dir: root.clone(),
        config_dir: root.join("config"),
        settings_dir: root.clone(),
        app_path: root.join("bytepad.exe"),
        locale: "en".into(),
        disabled: vec!["skipped.dll".into()],
        ..HostConfig::default()
    };
    let client = PluginClient::spawn(config, Box::new(|| {})).unwrap();
    let editor = FakeEditor::new("C:\\work\\è.txt", "abc");
    let mut session = Session { client, editor };

    let events = session.wait(|event| *event == PluginEvent::Ready);
    let failures: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            PluginEvent::LoadFailed { file, reason } => Some((file.as_str(), reason.clone())),
            _ => None,
        })
        .collect();
    let foreign = LoadFailure::WrongArchitecture {
        expected: Machine::HOST,
        found: Machine::Other(0x0200),
    };
    assert_eq!(
        failures,
        [
            ("Foreign.dll", foreign),
            ("Text.dll", LoadFailure::NotALibrary)
        ]
    );
    let sample = session.client.plugins()[0].clone();
    assert_eq!(sample.name, "Sample");
    assert_eq!(sample.commands.len(), 7);
    assert!(sample.commands[3].separator);
    assert_eq!(sample.commands[0].shortcut.unwrap().key, b'K');
    session.client.notify(EditorNotification::Ready);

    session.editor.set_selections(ViewId::Main, vec![(1, 2)], 0);
    session.run("Insert text");
    assert_eq!(session.text(), "ahello from pluginc");

    session.run("Upper case");
    assert_eq!(session.text(), "AHELLO FROM PLUGINC");

    session.set_text("");
    session.run("Append path");
    assert_eq!(session.text(), "C:\\work\\è.txt");

    session.set_text("a=1 b=2 c=3");
    session.run("Swap pairs");
    assert_eq!(session.text(), "1=a 2=b 3=c");

    session.set_text("");
    let events = session.run("Show panel");
    assert_eq!(session.text(), "true true true true");
    let id = session.command("Show panel");
    assert!(events.contains(&PluginEvent::MenuChecked { id, checked: true }));

    session.set_text("");
    session.run("Append in background");
    let deadline = Instant::now() + TIMEOUT;
    while session.text() != "from a thread" {
        assert!(Instant::now() < deadline);
        session
            .client
            .poll(&mut session.editor, Duration::from_millis(8));
    }

    session.set_text("x");
    let ticket = session
        .client
        .notify(EditorNotification::FileBeforeSave(BufferId(1)))
        .unwrap();
    session.wait(|event| *event == PluginEvent::NotificationHandled(ticket));
    assert_eq!(session.text(), "x\n");

    session.client.shutdown();
}
