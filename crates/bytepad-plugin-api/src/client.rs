use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use crate::adapter::{Adapter, AdapterConfig};
use crate::notification::{EditorNotification, NotificationTicket};
use crate::paths::PathStyle;
use crate::pe::Machine;
use crate::port::EditorPort;
use crate::protocol::{
    ClientMessage, HostMessage, LoadFailure, PROTOCOL_VERSION, PluginInfo, Reply, Setup, Target,
    read_message, write_message,
};
use crate::types::{CommandId, StatusField};

const INBOX_CAPACITY: usize = 256;
const IDLE_SLICE: Duration = Duration::from_millis(2);
const SHUTDOWN_GRACE: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, Default)]
pub struct HostConfig {
    pub host: PathBuf,
    pub launcher: Option<PathBuf>,
    pub plugins_dir: PathBuf,
    pub config_dir: PathBuf,
    pub settings_dir: PathBuf,
    pub app_path: PathBuf,
    pub locale: String,
    pub dark: bool,
    pub disabled: Vec<String>,
}

impl HostConfig {
    fn paths(&self) -> PathStyle {
        if cfg!(unix) && self.launcher.is_some() {
            PathStyle::WineDrive
        } else {
            PathStyle::Native
        }
    }

    fn adapter(&self) -> AdapterConfig {
        let text = |path: &PathBuf| path.to_string_lossy().into_owned();
        AdapterConfig {
            plugins_dir: text(&self.plugins_dir),
            config_dir: text(&self.config_dir),
            settings_dir: text(&self.settings_dir),
            app_path: text(&self.app_path),
            locale: self.locale.clone(),
            dark: self.dark,
            paths: self.paths(),
        }
    }

    fn setup(&self) -> Setup {
        Setup {
            plugins_dir: self.paths().to_plugin(&self.plugins_dir.to_string_lossy()),
            locale: self.locale.clone(),
            dark: self.dark,
            disabled: self.disabled.clone(),
        }
    }

    fn command(&self) -> Command {
        match &self.launcher {
            Some(launcher) => {
                let mut command = Command::new(launcher);
                command.arg(&self.host);
                command
            }
            None => Command::new(&self.host),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginEvent {
    HostStarted { machine: Machine },
    IncompatibleHost { version: u32 },
    Loaded(PluginInfo),
    LoadFailed { file: String, reason: LoadFailure },
    Ready,
    MenuChecked { id: CommandId, checked: bool },
    ShortcutRemoved { id: CommandId },
    CommandFinished { id: CommandId },
    NotificationHandled(NotificationTicket),
    StatusText { field: StatusField, text: String },
    Crashed { plugin: Option<String> },
}

type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct PluginClient {
    adapter: Adapter,
    inbox: Receiver<HostMessage>,
    outbox: Option<Sender<ClientMessage>>,
    held: Option<HostMessage>,
    signalled: Arc<AtomicBool>,
    wake: Wake,
    child: Option<Child>,
    plugins: Vec<PluginInfo>,
    loading: Option<String>,
    running: Vec<CommandId>,
    tickets: u32,
    alive: bool,
}

impl PluginClient {
    pub fn spawn(config: HostConfig, wake: Box<dyn Fn() + Send + Sync>) -> io::Result<Self> {
        let mut command = config.command();
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let streams = child.stdout.take().zip(child.stdin.take());
        let Some((output, input)) = streams else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        let mut client = Self::connect(output, input, &config, wake)?;
        client.child = Some(child);
        Ok(client)
    }

    pub fn connect(
        reader: impl Read + Send + 'static,
        writer: impl Write + Send + 'static,
        config: &HostConfig,
        wake: Box<dyn Fn() + Send + Sync>,
    ) -> io::Result<Self> {
        let wake: Wake = Arc::from(wake);
        let signalled = Arc::new(AtomicBool::new(false));
        let (inbox_sender, inbox) = mpsc::sync_channel(INBOX_CAPACITY);
        let (outbox, outbox_receiver) = mpsc::channel();
        let signal = signalled.clone();
        let reader_wake = wake.clone();
        thread::Builder::new()
            .name("plugin-reader".into())
            .spawn(move || read_loop(reader, inbox_sender, &signal, &reader_wake))?;
        thread::Builder::new()
            .name("plugin-writer".into())
            .spawn(move || write_loop(writer, &outbox_receiver))?;
        let client = Self {
            adapter: Adapter::new(config.adapter()),
            inbox,
            outbox: Some(outbox),
            held: None,
            signalled,
            wake,
            child: None,
            plugins: Vec::new(),
            loading: None,
            running: Vec::new(),
            tickets: 0,
            alive: true,
        };
        client.send(ClientMessage::Configure(config.setup()));
        Ok(client)
    }

    pub fn poll(&mut self, port: &mut dyn EditorPort, budget: Duration) -> Vec<PluginEvent> {
        let deadline = Instant::now() + budget;
        let mut events = Vec::new();
        if !self.alive {
            return events;
        }
        self.signalled.store(true, Ordering::Release);
        let mut served = false;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let message = match self.held.take() {
                Some(message) => Ok(message),
                None if (served || self.is_command_running()) && !left.is_zero() => {
                    self.inbox.recv_timeout(left.min(IDLE_SLICE))
                }
                None => self.try_receive(),
            };
            match message {
                Ok(message) => {
                    served |= matches!(message, HostMessage::Request { .. });
                    self.receive(port, message, &mut events);
                    if !self.alive {
                        break;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.signalled.store(false, Ordering::Release);
                    match self.try_receive() {
                        Ok(message) => {
                            self.signalled.store(true, Ordering::Release);
                            self.held = Some(message);
                        }
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => {
                            self.lose_host(&mut events);
                            break;
                        }
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    self.lose_host(&mut events);
                    break;
                }
            }
            if Instant::now() >= deadline {
                self.signalled.store(false, Ordering::Release);
                (self.wake)();
                break;
            }
        }
        if !served {
            self.adapter.release_caches();
        }
        events.append(&mut self.adapter.take_events());
        events
    }

    pub fn run_command(&mut self, id: CommandId) {
        if self.alive {
            self.running.push(id);
            self.send(ClientMessage::RunCommand(id));
        }
    }

    pub fn notify(&mut self, notification: EditorNotification) -> Option<NotificationTicket> {
        if !self.alive {
            return None;
        }
        self.adapter.observe(&notification);
        let awaited = notification.is_awaited();
        let natives = notification.into_native(self.adapter.modified_mask());
        let mut ticket = 0;
        for notification in natives {
            if awaited {
                self.tickets = self.tickets.wrapping_add(1).max(1);
                ticket = self.tickets;
            }
            self.send(ClientMessage::Notify {
                ticket,
                notification,
            });
        }
        (ticket != 0).then_some(NotificationTicket(ticket))
    }

    pub fn plugins(&self) -> &[PluginInfo] {
        &self.plugins
    }

    pub fn unknown_messages(&self) -> &[(Target, u32)] {
        self.adapter.unknown_messages()
    }

    pub fn is_command_running(&self) -> bool {
        !self.running.is_empty()
    }

    pub fn is_alive(&mut self) -> bool {
        self.alive
    }

    pub fn shutdown(mut self) {
        if !self.alive {
            return;
        }
        self.send(ClientMessage::Shutdown);
        let deadline = Instant::now() + SHUTDOWN_GRACE;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            let message = match self.held.take() {
                Some(message) => Ok(message),
                None => self.inbox.recv_timeout(left),
            };
            match message {
                Ok(HostMessage::Request { id, .. }) => self.send(ClientMessage::Reply {
                    id,
                    reply: Reply::default(),
                }),
                Ok(_) => {}
                Err(_) => break,
            }
        }
    }

    fn try_receive(&self) -> Result<HostMessage, RecvTimeoutError> {
        self.inbox.try_recv().map_err(|error| match error {
            TryRecvError::Empty => RecvTimeoutError::Timeout,
            TryRecvError::Disconnected => RecvTimeoutError::Disconnected,
        })
    }

    fn send(&self, message: ClientMessage) {
        if let Some(outbox) = &self.outbox {
            let _ = outbox.send(message);
        }
    }

    fn receive(
        &mut self,
        port: &mut dyn EditorPort,
        message: HostMessage,
        events: &mut Vec<PluginEvent>,
    ) {
        match message {
            HostMessage::Hello { version, machine } => {
                if version == PROTOCOL_VERSION {
                    events.push(PluginEvent::HostStarted { machine });
                } else {
                    events.push(PluginEvent::IncompatibleHost { version });
                    self.disconnect();
                }
            }
            HostMessage::Loading { file } => self.loading = Some(file),
            HostMessage::Loaded(info) => {
                self.loading = None;
                events.push(PluginEvent::Loaded(info.clone()));
                self.plugins.push(info);
            }
            HostMessage::LoadFailed { file, reason } => {
                self.loading = None;
                events.push(PluginEvent::LoadFailed { file, reason });
            }
            HostMessage::Ready => events.push(PluginEvent::Ready),
            HostMessage::Request { id, request } => {
                let reply = self.adapter.handle(port, &request);
                for notification in port.take_notifications() {
                    self.notify(notification);
                }
                self.send(ClientMessage::Reply { id, reply });
            }
            HostMessage::MenuChecked { id, checked } => {
                if let Some(command) = self.command_mut(id) {
                    command.checked = checked;
                }
                events.push(PluginEvent::MenuChecked { id, checked });
            }
            HostMessage::ShortcutRemoved { id } => {
                if let Some(command) = self.command_mut(id) {
                    command.shortcut = None;
                }
                events.push(PluginEvent::ShortcutRemoved { id });
            }
            HostMessage::CommandDone { id } => {
                if let Some(index) = self.running.iter().rposition(|&running| running == id) {
                    self.running.remove(index);
                }
                events.push(PluginEvent::CommandFinished { id });
            }
            HostMessage::NotificationDone { ticket } => {
                events.push(PluginEvent::NotificationHandled(NotificationTicket(ticket)));
            }
        }
    }

    fn command_mut(&mut self, id: CommandId) -> Option<&mut crate::protocol::PluginCommand> {
        self.plugins
            .iter_mut()
            .flat_map(|plugin| &mut plugin.commands)
            .find(|command| command.id == id)
    }

    fn lose_host(&mut self, events: &mut Vec<PluginEvent>) {
        let culprit = self.loading.take().or_else(|| {
            let id = *self.running.last()?;
            let owner = self
                .plugins
                .iter()
                .find(|plugin| plugin.commands.iter().any(|command| command.id == id))?;
            Some(owner.file.clone())
        });
        events.push(PluginEvent::Crashed { plugin: culprit });
        self.disconnect();
    }

    fn disconnect(&mut self) {
        self.alive = false;
        self.running.clear();
        self.plugins.clear();
        self.outbox = None;
        self.stop_child();
    }

    fn stop_child(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for PluginClient {
    fn drop(&mut self) {
        self.outbox = None;
        self.stop_child();
    }
}

fn read_loop(
    reader: impl Read,
    inbox: SyncSender<HostMessage>,
    signalled: &AtomicBool,
    wake: &Wake,
) {
    let mut reader = BufReader::new(reader);
    while let Ok(Some(message)) = read_message(&mut reader) {
        if inbox.send(message).is_err() {
            return;
        }
        if !signalled.swap(true, Ordering::AcqRel) {
            wake();
        }
    }
    drop(inbox);
    wake();
}

fn write_loop(writer: impl Write, outbox: &Receiver<ClientMessage>) {
    let mut writer = BufWriter::new(writer);
    while let Ok(message) = outbox.recv() {
        if write_message(&mut writer, &message).is_err() {
            return;
        }
    }
}
