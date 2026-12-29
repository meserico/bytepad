use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ptr::null_mut;
use std::rc::Rc;

use bytepad_plugin_api::protocol::{ClientMessage, Reply};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::HMENU;

use super::docking::Dock;
use super::plugins::Plugin;

#[derive(Default)]
pub struct TextCache {
    pub revision: i64,
    pub bytes: Vec<u8>,
}

pub struct State {
    pub main: Cell<HWND>,
    pub editors: [Cell<HWND>; 2],
    pub main_menu: Cell<HMENU>,
    pub plugin_menu: Cell<HMENU>,
    pub plugins: RefCell<Vec<Rc<Plugin>>>,
    pub dialogs: RefCell<Vec<HWND>>,
    pub docks: RefCell<Vec<Dock>>,
    pub texts: [RefCell<TextCache>; 2],
    pub replies: RefCell<HashMap<u32, Reply>>,
    pub deferred: RefCell<VecDeque<ClientMessage>>,
    pub last_request: Cell<u32>,
    pub closed: Cell<bool>,
    pub finished: Cell<bool>,
}

thread_local! {
    static STATE: State = State {
        main: Cell::new(null_mut()),
        editors: [Cell::new(null_mut()), Cell::new(null_mut())],
        main_menu: Cell::new(null_mut()),
        plugin_menu: Cell::new(null_mut()),
        plugins: RefCell::default(),
        dialogs: RefCell::default(),
        docks: RefCell::default(),
        texts: [RefCell::default(), RefCell::default()],
        replies: RefCell::default(),
        deferred: RefCell::default(),
        last_request: Cell::new(0),
        closed: Cell::new(false),
        finished: Cell::new(false),
    };
}

pub fn with<T>(action: impl FnOnce(&State) -> T) -> T {
    STATE.with(action)
}

pub fn main_window() -> HWND {
    with(|state| state.main.get())
}
