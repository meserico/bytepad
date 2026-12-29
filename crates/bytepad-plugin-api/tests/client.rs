mod support;

use std::io::{PipeReader, PipeWriter, pipe};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use bytepad_plugin_api::pe::Machine;
use bytepad_plugin_api::protocol::{
    ClientMessage, HostMessage, PROTOCOL_VERSION, PluginCommand, PluginInfo, Reply, Request,
    Target, read_message, write_message,
};
use bytepad_plugin_api::{
    BufferId, CommandId, EditorNotification, HostConfig, PluginClient, PluginEvent,
    host_messages as msg, sci,
};
use support::FakeEditor;

const COMMAND: CommandId = CommandId(22000);

struct MockHost {
    input: PipeReader,
    output: PipeWriter,
    next_id: u32,
}

impl MockHost {
    fn send(&mut self, message: HostMessage) {
        write_message(&mut self.output, &message).unwrap();
    }

    fn receive(&mut self) -> Option<ClientMessage> {
        read_message(&mut self.input).unwrap()
    }

    fn request(&mut self, target: Target, message: u32, wparam: i64, text: &str) -> u32 {
        self.next_id += 1;
        self.send(HostMessage::Request {
            id: self.next_id,
            request: Request {
                target,
                message,
                wparam,
                lparam: 1,
                text: text.into(),
                ..Request::default()
            },
        });
        self.next_id
    }

    fn reply(&mut self, expected: u32) -> Reply {
        match self.receive() {
            Some(ClientMessage::Reply { id, reply }) if id == expected => reply,
            other => panic!("unexpected message {other:?}"),
        }
    }

    fn call(&mut self, target: Target, message: u32, wparam: i64, text: &str) -> Reply {
        let id = self.request(target, message, wparam, text);
        self.reply(id)
    }

    fn start(&mut self) {
        assert!(matches!(self.receive(), Some(ClientMessage::Configure(_))));
        self.send(HostMessage::Hello {
            version: PROTOCOL_VERSION,
            machine: Machine::X64,
        });
        self.send(HostMessage::Loading {
            file: "mock.dll".into(),
        });
        self.send(HostMessage::Loaded(PluginInfo {
            file: "mock.dll".into(),
            name: "Mock".into(),
            version: None,
            commands: vec![PluginCommand {
                id: COMMAND,
                name: "Go".into(),
                ..PluginCommand::default()
            }],
        }));
        self.send(HostMessage::Ready);
    }
}

fn start(
    script: impl FnOnce(MockHost) + Send + 'static,
) -> (PluginClient, JoinHandle<()>, Arc<AtomicUsize>) {
    let (input, client_output) = pipe().unwrap();
    let (client_input, output) = pipe().unwrap();
    let host = thread::spawn(move || {
        script(MockHost {
            input,
            output,
            next_id: 0,
        });
    });
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = wakes.clone();
    let client = PluginClient::connect(
        client_input,
        client_output,
        &HostConfig::default(),
        Box::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }),
    )
    .unwrap();
    (client, host, wakes)
}

fn wait_for(
    client: &mut PluginClient,
    editor: &mut FakeEditor,
    done: impl Fn(&PluginEvent) -> bool,
) -> Vec<PluginEvent> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut events = Vec::new();
    while !events.iter().any(&done) {
        assert!(Instant::now() < deadline, "timed out with {events:?}");
        events.extend(client.poll(editor, Duration::from_millis(5)));
        thread::sleep(Duration::from_micros(200));
    }
    events
}

#[test]
fn loads_plugins_and_runs_commands() {
    let (mut client, host, wakes) = start(|mut host| {
        host.start();
        assert_eq!(host.receive(), Some(ClientMessage::RunCommand(COMMAND)));
        for _ in 0..2000 {
            host.call(Target::Main, sci::APPEND_TEXT, 1, "x");
        }
        let text = host.call(Target::Main, sci::GET_TEXT, 1 << 20, "");
        assert_eq!(text.data.len(), 2000);
        host.send(HostMessage::MenuChecked {
            id: COMMAND,
            checked: true,
        });
        host.send(HostMessage::CommandDone { id: COMMAND });
        assert_eq!(host.receive(), Some(ClientMessage::Shutdown));
        host.call(Target::Main, sci::GET_LENGTH, 0, "");
    });
    let mut editor = FakeEditor::new("/a.txt", "");
    let events = wait_for(&mut client, &mut editor, |e| *e == PluginEvent::Ready);
    assert!(matches!(events[0], PluginEvent::HostStarted { .. }));
    assert_eq!(client.plugins()[0].name, "Mock");
    client.run_command(COMMAND);
    assert!(client.is_command_running());
    let finished = PluginEvent::CommandFinished { id: COMMAND };
    let events = wait_for(&mut client, &mut editor, |e| *e == finished);
    assert!(events.contains(&PluginEvent::MenuChecked {
        id: COMMAND,
        checked: true
    }));
    assert!(client.plugins()[0].commands[0].checked);
    assert!(!client.is_command_running());
    assert_eq!(editor.doc().text.len(), 2000);
    assert!(wakes.load(Ordering::SeqCst) > 0);
    client.shutdown();
    host.join().unwrap();
}

#[test]
fn nested_requests_and_notifications_keep_their_order() {
    let (mut client, host, _) = start(|mut host| {
        host.start();
        let outer = host.request(Target::Host, msg::OPEN_FILE, 0, "/b.txt");
        let Some(ClientMessage::Notify {
            ticket: 0,
            notification,
        }) = host.receive()
        else {
            panic!("expected the opened notification");
        };
        assert_eq!(notification.code, msg::notify::FILE_OPENED);
        assert_eq!(notification.id, 2);
        let inner = host.request(Target::Host, msg::GET_FULL_CURRENT_PATH, 0, "");
        assert!(matches!(host.receive(), Some(ClientMessage::Notify { .. })));
        assert_eq!(host.reply(outer).value, 1);
        assert_eq!(host.reply(inner).data, b"/b.txt");
        let Some(ClientMessage::Notify { ticket, .. }) = host.receive() else {
            panic!("expected the save notification");
        };
        host.call(Target::Main, sci::SET_TEXT, 0, "trimmed");
        host.send(HostMessage::NotificationDone { ticket });
        host.receive();
    });
    let mut editor = FakeEditor::new("/a.txt", "");
    wait_for(&mut client, &mut editor, |e| *e == PluginEvent::Ready);
    while editor.documents.len() < 2 {
        client.poll(&mut editor, Duration::from_millis(5));
    }
    let ticket = client
        .notify(EditorNotification::FileBeforeSave(BufferId(2)))
        .unwrap();
    let handled = PluginEvent::NotificationHandled(ticket);
    wait_for(&mut client, &mut editor, |e| *e == handled);
    assert_eq!(editor.doc().text, "trimmed");
    client.shutdown();
    host.join().unwrap();
}

#[test]
fn a_dying_host_is_reported_with_the_culprit() {
    let (mut client, host, wakes) = start(|mut host| {
        host.start();
        host.receive();
        host.request(Target::Main, sci::GET_LENGTH, 0, "");
    });
    let mut editor = FakeEditor::new("/a.txt", "");
    wait_for(&mut client, &mut editor, |e| *e == PluginEvent::Ready);
    client.run_command(COMMAND);
    host.join().unwrap();
    let events = wait_for(&mut client, &mut editor, |e| {
        matches!(e, PluginEvent::Crashed { .. })
    });
    assert!(events.contains(&PluginEvent::Crashed {
        plugin: Some("mock.dll".into())
    }));
    assert!(!client.is_alive());
    assert!(client.plugins().is_empty());
    assert!(wakes.load(Ordering::SeqCst) > 0);
    client.run_command(COMMAND);
    assert!(client.poll(&mut editor, Duration::ZERO).is_empty());
}

#[test]
fn garbage_and_foreign_versions_disconnect() {
    let (mut client, host, _) = start(|mut host| {
        host.send(HostMessage::Hello {
            version: 99,
            machine: Machine::X64,
        });
    });
    let mut editor = FakeEditor::new("/a.txt", "");
    let foreign = PluginEvent::IncompatibleHost { version: 99 };
    wait_for(&mut client, &mut editor, |e| *e == foreign);
    assert!(!client.is_alive());
    host.join().unwrap();

    let (mut client, host, _) = start(|mut host| {
        use std::io::Write;
        host.output.write_all(&[3, 0, 0, 0, 200, 1, 2]).unwrap();
    });
    wait_for(&mut client, &mut editor, |e| {
        *e == PluginEvent::Crashed { plugin: None }
    });
    host.join().unwrap();
}

#[test]
fn a_waiting_command_does_not_block_the_frame() {
    let (mut client, host, _) = start(|mut host| {
        host.start();
        host.receive();
        host.receive();
    });
    let mut editor = FakeEditor::new("/a.txt", "");
    wait_for(&mut client, &mut editor, |e| *e == PluginEvent::Ready);
    client.run_command(COMMAND);
    let started = Instant::now();
    client.poll(&mut editor, Duration::from_millis(500));
    assert!(started.elapsed() < Duration::from_millis(250));
    client.shutdown();
    host.join().unwrap();
}
