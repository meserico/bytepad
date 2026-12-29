use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::os::windows::io::FromRawHandle;
use std::ptr::null_mut;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use bytepad_plugin_api::protocol::{
    ClientMessage, HostMessage, Reply, Request, read_message, write_message,
};
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
};
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

use super::state::{main_window, with};
use super::{plugins, windows};

const EXIT_GRACE: Duration = Duration::from_secs(3);

enum Incoming {
    Message(ClientMessage),
    Closed,
}

static INBOX: Mutex<VecDeque<Incoming>> = Mutex::new(VecDeque::new());
static ARRIVED: Condvar = Condvar::new();
static OUTPUT: Mutex<Option<BufWriter<File>>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn take_standard_streams() -> Option<(File, File)> {
    // SAFETY: the handles are taken once and detached from the process slots, so nothing else
    // closes them or writes to the protocol stream.
    unsafe {
        let input = GetStdHandle(STD_INPUT_HANDLE);
        let output = GetStdHandle(STD_OUTPUT_HANDLE);
        if [input, output]
            .iter()
            .any(|handle| handle.is_null() || *handle == INVALID_HANDLE_VALUE)
        {
            return None;
        }
        for slot in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            SetStdHandle(slot, null_mut());
        }
        Some((File::from_raw_handle(input), File::from_raw_handle(output)))
    }
}

pub fn start((input, output): (File, File)) -> bool {
    *lock(&OUTPUT) = Some(BufWriter::new(output));
    let window = main_window() as usize;
    thread::Builder::new()
        .name("protocol-reader".into())
        .spawn(move || {
            let mut reader = BufReader::new(input);
            while let Ok(Some(message)) = read_message(&mut reader) {
                push(Incoming::Message(message), window);
            }
            push(Incoming::Closed, window);
            thread::sleep(EXIT_GRACE);
            std::process::exit(0);
        })
        .is_ok()
}

fn push(message: Incoming, window: usize) {
    lock(&INBOX).push_back(message);
    ARRIVED.notify_one();
    wake(window);
}

fn wake(window: usize) {
    // SAFETY: posting to a window handle is allowed from every thread.
    unsafe { PostMessageW(window as _, windows::WM_INBOX, 0, 0) };
}

pub fn send(message: &HostMessage) {
    if let Some(output) = lock(&OUTPUT).as_mut() {
        let _ = write_message(output, message);
    }
}

fn wait_incoming() -> Incoming {
    let inbox = lock(&INBOX);
    let mut inbox = ARRIVED
        .wait_while(inbox, |inbox| inbox.is_empty())
        .unwrap_or_else(PoisonError::into_inner);
    inbox.pop_front().unwrap_or(Incoming::Closed)
}

pub fn wait_message() -> Option<ClientMessage> {
    match wait_incoming() {
        Incoming::Message(message) => Some(message),
        Incoming::Closed => None,
    }
}

pub fn call(request: Request) -> Reply {
    if with(|state| state.closed.get()) {
        return Reply::default();
    }
    let id = with(|state| {
        let id = state.last_request.get().wrapping_add(1);
        state.last_request.set(id);
        id
    });
    send(&HostMessage::Request { id, request });
    loop {
        if let Some(reply) = with(|state| state.replies.borrow_mut().remove(&id)) {
            return reply;
        }
        match wait_incoming() {
            Incoming::Message(ClientMessage::Reply { id: other, reply }) => {
                with(|state| state.replies.borrow_mut().insert(other, reply));
            }
            Incoming::Message(ClientMessage::Notify {
                ticket,
                notification,
            }) => {
                plugins::notify(&notification);
                acknowledge(ticket);
            }
            Incoming::Message(message) => {
                with(|state| state.deferred.borrow_mut().push_back(message));
                wake(main_window() as usize);
            }
            Incoming::Closed => {
                close();
                return Reply::default();
            }
        }
        if with(|state| state.closed.get()) {
            return Reply::default();
        }
    }
}

fn acknowledge(ticket: u32) {
    if ticket != 0 {
        send(&HostMessage::NotificationDone { ticket });
    }
}

fn close() {
    with(|state| {
        state.closed.set(true);
        state
            .deferred
            .borrow_mut()
            .push_back(ClientMessage::Shutdown);
    });
    wake(main_window() as usize);
}

pub fn drain() {
    loop {
        let deferred = with(|state| state.deferred.borrow_mut().pop_front());
        let message = match deferred {
            Some(message) => message,
            None => match lock(&INBOX).pop_front() {
                Some(Incoming::Message(message)) => message,
                Some(Incoming::Closed) => {
                    close();
                    continue;
                }
                None => return,
            },
        };
        match message {
            ClientMessage::Configure(_) => {}
            ClientMessage::Reply { id, reply } => {
                with(|state| state.replies.borrow_mut().insert(id, reply));
            }
            ClientMessage::RunCommand(id) => {
                plugins::run_command(id.0);
                send(&HostMessage::CommandDone { id });
            }
            ClientMessage::Notify {
                ticket,
                notification,
            } => {
                plugins::notify(&notification);
                acknowledge(ticket);
            }
            ClientMessage::Shutdown => {
                plugins::finish();
                windows::quit();
                return;
            }
        }
    }
}
