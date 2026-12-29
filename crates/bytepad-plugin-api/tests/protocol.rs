use std::io::Cursor;

use bytepad_plugin_api::notification::{NativeNotification, NotificationSource};
use bytepad_plugin_api::pe::Machine;
use bytepad_plugin_api::protocol::{
    ClientMessage, HostMessage, LoadFailure, PluginCommand, PluginInfo, Reply, Request, Setup,
    Shortcut, Target, Wire, read_message, write_message,
};
use bytepad_plugin_api::{CommandId, EditorNotification, ViewId, sci};

fn round_trip<T: Wire + PartialEq + std::fmt::Debug>(message: T) {
    let mut bytes = Vec::new();
    write_message(&mut bytes, &message).unwrap();
    let decoded: T = read_message(&mut Cursor::new(&bytes)).unwrap().unwrap();
    assert_eq!(decoded, message);
    let payload = message.to_bytes();
    for end in 0..payload.len() {
        assert!(T::from_bytes(&payload[..end]).is_err());
    }
}

#[test]
fn host_messages_round_trip() {
    round_trip(HostMessage::Hello {
        version: 1,
        machine: Machine::Arm64,
    });
    round_trip(HostMessage::Loading { file: "a".into() });
    round_trip(HostMessage::Loaded(PluginInfo {
        file: "a.dll".into(),
        name: "È".into(),
        version: Some("1.2".into()),
        commands: vec![PluginCommand {
            id: CommandId(22000),
            name: "Run".into(),
            shortcut: Some(Shortcut {
                ctrl: true,
                alt: false,
                shift: true,
                key: 0x41,
            }),
            checked: true,
            separator: false,
        }],
    }));
    for reason in [
        LoadFailure::NotALibrary,
        LoadFailure::WrongArchitecture {
            expected: Machine::X64,
            found: Machine::Other(7),
        },
        LoadFailure::System(126),
        LoadFailure::NotUnicode,
        LoadFailure::MissingExport("setInfo".into()),
        LoadFailure::NoCommands,
    ] {
        round_trip(HostMessage::LoadFailed {
            file: "b.dll".into(),
            reason,
        });
    }
    round_trip(HostMessage::Request {
        id: u32::MAX,
        request: Request {
            target: Target::Second,
            message: 2170,
            wparam: i64::MIN,
            lparam: i64::MAX,
            range: (-1, 300),
            text: vec![0, 255],
            extra: vec![vec![1], Vec::new()],
        },
    });
    round_trip(HostMessage::NotificationDone { ticket: 9 });
}

#[test]
fn client_messages_round_trip() {
    round_trip(ClientMessage::Configure(Setup {
        plugins_dir: "C:\\p".into(),
        locale: "it".into(),
        dark: true,
        disabled: vec!["x.dll".into()],
    }));
    round_trip(ClientMessage::Reply {
        id: 4,
        reply: Reply {
            value: -1,
            range: (5, 6),
            data: b"abc".to_vec(),
            items: vec![b"d".to_vec()],
        },
    });
    round_trip(ClientMessage::Notify {
        ticket: 1,
        notification: NativeNotification {
            source: NotificationSource::Second,
            code: 2008,
            position: 1 << 40,
            text: Some(b"t".to_vec()),
            ..NativeNotification::default()
        },
    });
}

#[test]
fn damaged_streams_are_errors() {
    let huge = u32::MAX.to_le_bytes();
    assert!(read_message::<HostMessage>(&mut Cursor::new(huge)).is_err());
    let lying = [&(1u32 << 29).to_le_bytes()[..], b"abc"].concat();
    assert!(read_message::<HostMessage>(&mut Cursor::new(lying)).is_err());
    let empty: &[u8] = &[];
    assert_eq!(
        read_message::<HostMessage>(&mut Cursor::new(empty)).unwrap(),
        None
    );
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    for _ in 0..20_000 {
        let bytes: Vec<u8> = (0..24)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed % 23) as u8
            })
            .collect();
        let _ = HostMessage::from_bytes(&bytes);
        let _ = ClientMessage::from_bytes(&bytes);
    }
}

#[test]
fn modifications_split_into_native_notifications() {
    let replace = EditorNotification::Modified {
        view: ViewId::Main,
        position: 3,
        inserted: "x\ny\r\n".into(),
        deleted: "z".into(),
        line: 0,
        origin: Default::default(),
    };
    let natives = replace.clone().into_native(3);
    assert_eq!(natives.len(), 2);
    assert_eq!(natives[0].modification, 0x12);
    assert_eq!(natives[1].modification, 0x11);
    assert_eq!(natives[1].lines_added, 2);
    assert_eq!(natives[1].code, sci::notify::MODIFIED);
    assert_eq!(replace.into_native(sci::MOD_DELETE_TEXT).len(), 1);
}
