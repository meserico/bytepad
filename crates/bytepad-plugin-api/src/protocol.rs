use std::io::{self, Read, Write};

use crate::codec::{DecodeError, Decoded, Decoder, Encoder};
use crate::notification::{NativeNotification, NotificationSource};
use crate::pe::Machine;
use crate::types::CommandId;

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_FRAME: u32 = 1 << 30;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Target {
    #[default]
    Host,
    Main,
    Second,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub target: Target,
    pub message: u32,
    pub wparam: i64,
    pub lparam: i64,
    pub range: (i64, i64),
    pub text: Vec<u8>,
    pub extra: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub value: i64,
    pub range: (i64, i64),
    pub data: Vec<u8>,
    pub items: Vec<Vec<u8>>,
}

impl Reply {
    pub fn value(value: i64) -> Self {
        Self {
            value,
            ..Self::default()
        }
    }

    pub fn data(data: impl Into<Vec<u8>>) -> Self {
        let data = data.into();
        Self {
            value: data.len() as i64,
            data,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginCommand {
    pub id: CommandId,
    pub name: String,
    pub shortcut: Option<Shortcut>,
    pub checked: bool,
    pub separator: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginInfo {
    pub file: String,
    pub name: String,
    pub version: Option<String>,
    pub commands: Vec<PluginCommand>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadFailure {
    NotALibrary,
    WrongArchitecture { expected: Machine, found: Machine },
    System(u32),
    NotUnicode,
    MissingExport(String),
    NoCommands,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostMessage {
    Hello { version: u32, machine: Machine },
    Loading { file: String },
    Loaded(PluginInfo),
    LoadFailed { file: String, reason: LoadFailure },
    Ready,
    Request { id: u32, request: Request },
    MenuChecked { id: CommandId, checked: bool },
    CommandDone { id: CommandId },
    NotificationDone { ticket: u32 },
    ShortcutRemoved { id: CommandId },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    pub plugins_dir: String,
    pub locale: String,
    pub dark: bool,
    pub disabled: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientMessage {
    Configure(Setup),
    Reply {
        id: u32,
        reply: Reply,
    },
    RunCommand(CommandId),
    Notify {
        ticket: u32,
        notification: NativeNotification,
    },
    Shutdown,
}

pub trait Wire: Sized {
    fn encode(&self, out: &mut Encoder);
    fn decode(input: &mut Decoder<'_>) -> Decoded<Self>;

    fn to_bytes(&self) -> Vec<u8> {
        let mut out = Encoder::default();
        self.encode(&mut out);
        out.into_bytes()
    }

    fn from_bytes(bytes: &[u8]) -> Decoded<Self> {
        let mut input = Decoder::new(bytes);
        let value = Self::decode(&mut input)?;
        input.finish()?;
        Ok(value)
    }
}

pub fn write_message(out: &mut impl Write, message: &impl Wire) -> io::Result<()> {
    let bytes = message.to_bytes();
    let length = u32::try_from(bytes.len())
        .ok()
        .filter(|&length| length <= MAX_FRAME)
        .ok_or(io::ErrorKind::InvalidData)?;
    out.write_all(&length.to_le_bytes())?;
    out.write_all(&bytes)?;
    out.flush()
}

pub fn read_message<T: Wire>(input: &mut impl Read) -> io::Result<Option<T>> {
    let mut header = [0u8; 4];
    match input.read_exact(&mut header) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        other => other?,
    }
    let length = u32::from_le_bytes(header);
    if length > MAX_FRAME {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::with_capacity(length.min(1 << 16) as usize);
    input.take(u64::from(length)).read_to_end(&mut bytes)?;
    if bytes.len() != length as usize {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    T::from_bytes(&bytes)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

impl Wire for Request {
    fn encode(&self, out: &mut Encoder) {
        out.byte(self.target as u8);
        out.unsigned(self.message.into());
        out.signed(self.wparam);
        out.signed(self.lparam);
        out.signed(self.range.0);
        out.signed(self.range.1);
        out.blob(&self.text);
        out.unsigned(self.extra.len() as u64);
        self.extra.iter().for_each(|item| out.blob(item));
    }

    fn decode(input: &mut Decoder<'_>) -> Decoded<Self> {
        Ok(Self {
            target: match input.byte()? {
                0 => Target::Host,
                1 => Target::Main,
                2 => Target::Second,
                _ => return Err(DecodeError::Invalid),
            },
            message: input.uint()?,
            wparam: input.signed()?,
            lparam: input.signed()?,
            range: (input.signed()?, input.signed()?),
            text: input.blob()?,
            extra: input.list(Decoder::blob)?,
        })
    }
}

impl Wire for Reply {
    fn encode(&self, out: &mut Encoder) {
        out.signed(self.value);
        out.signed(self.range.0);
        out.signed(self.range.1);
        out.blob(&self.data);
        out.unsigned(self.items.len() as u64);
        self.items.iter().for_each(|item| out.blob(item));
    }

    fn decode(input: &mut Decoder<'_>) -> Decoded<Self> {
        Ok(Self {
            value: input.signed()?,
            range: (input.signed()?, input.signed()?),
            data: input.blob()?,
            items: input.list(Decoder::blob)?,
        })
    }
}

impl Wire for PluginCommand {
    fn encode(&self, out: &mut Encoder) {
        out.signed(self.id.0.into());
        out.text(&self.name);
        out.flag(self.shortcut.is_some());
        if let Some(shortcut) = self.shortcut {
            out.flag(shortcut.ctrl);
            out.flag(shortcut.alt);
            out.flag(shortcut.shift);
            out.byte(shortcut.key);
        }
        out.flag(self.checked);
        out.flag(self.separator);
    }

    fn decode(input: &mut Decoder<'_>) -> Decoded<Self> {
        Ok(Self {
            id: CommandId(input.int()?),
            name: input.text()?,
            shortcut: if input.flag()? {
                Some(Shortcut {
                    ctrl: input.flag()?,
                    alt: input.flag()?,
                    shift: input.flag()?,
                    key: input.byte()?,
                })
            } else {
                None
            },
            checked: input.flag()?,
            separator: input.flag()?,
        })
    }
}

impl Wire for PluginInfo {
    fn encode(&self, out: &mut Encoder) {
        out.text(&self.file);
        out.text(&self.name);
        out.flag(self.version.is_some());
        if let Some(version) = &self.version {
            out.text(version);
        }
        out.unsigned(self.commands.len() as u64);
        self.commands.iter().for_each(|command| command.encode(out));
    }

    fn decode(input: &mut Decoder<'_>) -> Decoded<Self> {
        Ok(Self {
            file: input.text()?,
            name: input.text()?,
            version: if input.flag()? {
                Some(input.text()?)
            } else {
                None
            },
            commands: input.list(PluginCommand::decode)?,
        })
    }
}

impl Wire for LoadFailure {
    fn encode(&self, out: &mut Encoder) {
        match self {
            LoadFailure::NotALibrary => out.byte(0),
            LoadFailure::WrongArchitecture { expected, found } => {
                out.byte(1);
                out.unsigned(expected.code().into());
                out.unsigned(found.code().into());
            }
            LoadFailure::System(code) => {
                out.byte(2);
                out.unsigned((*code).into());
            }
            LoadFailure::NotUnicode => out.byte(3),
            LoadFailure::MissingExport(name) => {
                out.byte(4);
                out.text(name);
            }
            LoadFailure::NoCommands => out.byte(5),
        }
    }

    fn decode(input: &mut Decoder<'_>) -> Decoded<Self> {
        Ok(match input.byte()? {
            0 => LoadFailure::NotALibrary,
            1 => LoadFailure::WrongArchitecture {
                expected: Machine::from_code(input.uint()?),
                found: Machine::from_code(input.uint()?),
            },
            2 => LoadFailure::System(input.uint()?),
            3 => LoadFailure::NotUnicode,
            4 => LoadFailure::MissingExport(input.text()?),
            5 => LoadFailure::NoCommands,
            _ => return Err(DecodeError::Invalid),
        })
    }
}

impl Wire for HostMessage {
    fn encode(&self, out: &mut Encoder) {
        match self {
            HostMessage::Hello { version, machine } => {
                out.byte(1);
                out.unsigned((*version).into());
                out.unsigned(machine.code().into());
            }
            HostMessage::Loading { file } => {
                out.byte(2);
                out.text(file);
            }
            HostMessage::Loaded(info) => {
                out.byte(3);
                info.encode(out);
            }
            HostMessage::LoadFailed { file, reason } => {
                out.byte(4);
                out.text(file);
                reason.encode(out);
            }
            HostMessage::Ready => out.byte(5),
            HostMessage::Request { id, request } => {
                out.byte(6);
                out.unsigned((*id).into());
                request.encode(out);
            }
            HostMessage::MenuChecked { id, checked } => {
                out.byte(7);
                out.signed(id.0.into());
                out.flag(*checked);
            }
            HostMessage::CommandDone { id } => {
                out.byte(8);
                out.signed(id.0.into());
            }
            HostMessage::NotificationDone { ticket } => {
                out.byte(9);
                out.unsigned((*ticket).into());
            }
            HostMessage::ShortcutRemoved { id } => {
                out.byte(10);
                out.signed(id.0.into());
            }
        }
    }

    fn decode(input: &mut Decoder<'_>) -> Decoded<Self> {
        Ok(match input.byte()? {
            1 => HostMessage::Hello {
                version: input.uint()?,
                machine: Machine::from_code(input.uint()?),
            },
            2 => HostMessage::Loading {
                file: input.text()?,
            },
            3 => HostMessage::Loaded(PluginInfo::decode(input)?),
            4 => HostMessage::LoadFailed {
                file: input.text()?,
                reason: LoadFailure::decode(input)?,
            },
            5 => HostMessage::Ready,
            6 => HostMessage::Request {
                id: input.uint()?,
                request: Request::decode(input)?,
            },
            7 => HostMessage::MenuChecked {
                id: CommandId(input.int()?),
                checked: input.flag()?,
            },
            8 => HostMessage::CommandDone {
                id: CommandId(input.int()?),
            },
            9 => HostMessage::NotificationDone {
                ticket: input.uint()?,
            },
            10 => HostMessage::ShortcutRemoved {
                id: CommandId(input.int()?),
            },
            _ => return Err(DecodeError::Invalid),
        })
    }
}

impl Wire for Setup {
    fn encode(&self, out: &mut Encoder) {
        out.text(&self.plugins_dir);
        out.text(&self.locale);
        out.flag(self.dark);
        out.unsigned(self.disabled.len() as u64);
        self.disabled.iter().for_each(|name| out.text(name));
    }

    fn decode(input: &mut Decoder<'_>) -> Decoded<Self> {
        Ok(Self {
            plugins_dir: input.text()?,
            locale: input.text()?,
            dark: input.flag()?,
            disabled: input.list(Decoder::text)?,
        })
    }
}

impl Wire for NativeNotification {
    fn encode(&self, out: &mut Encoder) {
        out.byte(match self.source {
            NotificationSource::Host => 0,
            NotificationSource::Main => 1,
            NotificationSource::Second => 2,
            NotificationSource::Buffer => 3,
        });
        out.unsigned(self.code.into());
        out.unsigned(self.id);
        out.unsigned(self.origin);
        for value in self.fields() {
            out.signed(value);
        }
        out.flag(self.text.is_some());
        if let Some(text) = &self.text {
            out.blob(text);
        }
    }

    fn decode(input: &mut Decoder<'_>) -> Decoded<Self> {
        let source = match input.byte()? {
            0 => NotificationSource::Host,
            1 => NotificationSource::Main,
            2 => NotificationSource::Second,
            3 => NotificationSource::Buffer,
            _ => return Err(DecodeError::Invalid),
        };
        Ok(Self {
            source,
            code: input.uint()?,
            id: input.unsigned()?,
            origin: input.unsigned()?,
            position: input.signed()?,
            length: input.signed()?,
            lines_added: input.signed()?,
            line: input.signed()?,
            ch: input.int()?,
            modifiers: input.int()?,
            modification: input.int()?,
            updated: input.int()?,
            list_type: input.int()?,
            margin: input.int()?,
            text: if input.flag()? {
                Some(input.blob()?)
            } else {
                None
            },
        })
    }
}

impl Wire for ClientMessage {
    fn encode(&self, out: &mut Encoder) {
        match self {
            ClientMessage::Configure(setup) => {
                out.byte(1);
                setup.encode(out);
            }
            ClientMessage::Reply { id, reply } => {
                out.byte(2);
                out.unsigned((*id).into());
                reply.encode(out);
            }
            ClientMessage::RunCommand(id) => {
                out.byte(3);
                out.signed(id.0.into());
            }
            ClientMessage::Notify {
                ticket,
                notification,
            } => {
                out.byte(4);
                out.unsigned((*ticket).into());
                notification.encode(out);
            }
            ClientMessage::Shutdown => out.byte(5),
        }
    }

    fn decode(input: &mut Decoder<'_>) -> Decoded<Self> {
        Ok(match input.byte()? {
            1 => ClientMessage::Configure(Setup::decode(input)?),
            2 => ClientMessage::Reply {
                id: input.uint()?,
                reply: Reply::decode(input)?,
            },
            3 => ClientMessage::RunCommand(CommandId(input.int()?)),
            4 => ClientMessage::Notify {
                ticket: input.uint()?,
                notification: NativeNotification::decode(input)?,
            },
            5 => ClientMessage::Shutdown,
            _ => return Err(DecodeError::Invalid),
        })
    }
}
