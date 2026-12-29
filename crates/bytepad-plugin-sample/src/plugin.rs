#![allow(non_snake_case)]

use std::ffi::{CStr, c_void};
use std::mem::{transmute, zeroed};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::thread;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Controls::NMHDR;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetParent, HICON, IsWindowVisible, SendMessageW, WS_POPUP,
};

const APPEND_TEXT: u32 = 2282;
const GET_DIRECT_FUNCTION: u32 = 2184;
const GET_DIRECT_POINTER: u32 = 2185;
const GET_TARGET_END: u32 = 2193;
const GET_TEXT: u32 = 2182;
const REPLACE_SEL: u32 = 2170;
const REPLACE_TARGET_RE: u32 = 2195;
const SEARCH_IN_TARGET: u32 = 2197;
const SET_SEARCH_FLAGS: u32 = 2198;
const SET_TARGET_RANGE: u32 = 2686;
const SET_TEXT: u32 = 2181;
const FIND_REGEXP: usize = 0x0020_0000;

const HOST: u32 = 0x400 + 1000;
const GET_CURRENT_EDITOR: u32 = HOST + 4;
const DOCK_SHOW: u32 = HOST + 30;
const DOCK_HIDE: u32 = HOST + 31;
const DOCK_REGISTER: u32 = HOST + 33;
const SET_MENU_ITEM_CHECK: u32 = HOST + 40;
const DOCK_FIND_WINDOW: u32 = HOST + 43;
const GET_FULL_CURRENT_PATH: u32 = 0x400 + 3001;

const NOTIFY_FILE_BEFORE_SAVE: u32 = 1007;

type DirectFunction = unsafe extern "C" fn(isize, u32, usize, isize) -> isize;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Handles {
    main: HWND,
    editors: [HWND; 2],
}

// SAFETY: window handles are plain identifiers that every thread may use.
unsafe impl Send for Handles {}
// SAFETY: window handles are plain identifiers that every thread may use.
unsafe impl Sync for Handles {}

#[repr(C)]
struct ShortcutKey {
    ctrl: u8,
    alt: u8,
    shift: u8,
    key: u8,
}

#[repr(C)]
pub struct CommandItem {
    name: [u16; 64],
    function: Option<unsafe extern "C" fn()>,
    id: i32,
    checked: u8,
    shortcut: *mut ShortcutKey,
}

#[repr(C)]
struct DockData {
    client: HWND,
    name: *const u16,
    dialog_id: i32,
    mask: u32,
    icon: HICON,
    extra: *const u16,
    float_rect: RECT,
    previous_container: i32,
    module: *const u16,
}

#[repr(C)]
pub struct Notification {
    header: NMHDR,
}

struct Items(*mut CommandItem, i32);

// SAFETY: the array is created once and only read or written on the host interface thread.
unsafe impl Send for Items {}
// SAFETY: the array is created once and only read or written on the host interface thread.
unsafe impl Sync for Items {}

static HANDLES: OnceLock<Handles> = OnceLock::new();
static ITEMS: OnceLock<Items> = OnceLock::new();

fn leaked_wide(text: &str) -> *mut u16 {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    Box::leak(units.into_boxed_slice()).as_mut_ptr()
}

fn host(message: u32, wparam: usize, lparam: isize) -> isize {
    let Some(handles) = HANDLES.get() else {
        return 0;
    };
    // SAFETY: the callers below follow the documented layout of each message.
    unsafe { SendMessageW(handles.main, message, wparam, lparam) }
}

fn editor_window() -> HWND {
    let mut index = 0i32;
    host(GET_CURRENT_EDITOR, 0, &raw mut index as isize);
    HANDLES.get().map_or(null_mut(), |handles| {
        handles.editors[usize::from(index == 1)]
    })
}

fn editor(message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: the callers below follow the documented layout of each message.
    unsafe { SendMessageW(editor_window(), message, wparam, lparam) }
}

fn direct() -> impl Fn(u32, usize, isize) -> isize + Send {
    let function = editor(GET_DIRECT_FUNCTION, 0, 0);
    let pointer = editor(GET_DIRECT_POINTER, 0, 0);
    // SAFETY: the editor returns the address of a function with this signature.
    let function: DirectFunction = unsafe { transmute(function as *const c_void) };
    // SAFETY: the callers below follow the documented layout of each message.
    move |message, wparam, lparam| unsafe { function(pointer, message, wparam, lparam) }
}

fn append(text: &str) {
    editor(APPEND_TEXT, text.len(), text.as_ptr() as isize);
}

unsafe extern "C" fn insert_text() {
    let text: &CStr = c"hello from plugin";
    editor(REPLACE_SEL, 0, text.as_ptr() as isize);
}

unsafe extern "C" fn upper_case() {
    let call = direct();
    let length = call(GET_TEXT, 0, 0) as usize;
    let mut buffer = vec![0u8; length + 1];
    call(GET_TEXT, length, buffer.as_mut_ptr() as isize);
    buffer.make_ascii_uppercase();
    call(SET_TEXT, 0, buffer.as_ptr() as isize);
}

unsafe extern "C" fn append_path() {
    let mut buffer = [0u16; 260];
    let found = host(
        GET_FULL_CURRENT_PATH,
        buffer.len(),
        buffer.as_mut_ptr() as isize,
    );
    let length = buffer.iter().position(|&unit| unit == 0).unwrap_or(0);
    if found != 0 {
        append(&String::from_utf16_lossy(&buffer[..length]));
    }
}

unsafe extern "C" fn swap_pairs() {
    let pattern = c"(\\w+)=(\\w+)";
    let template = c"\\2=\\1";
    editor(SET_SEARCH_FLAGS, FIND_REGEXP, 0);
    let mut start = 0;
    loop {
        editor(SET_TARGET_RANGE, start, editor(GET_TEXT, 0, 0));
        let found = editor(SEARCH_IN_TARGET, usize::MAX, pattern.as_ptr() as isize);
        if found < 0 {
            break;
        }
        editor(REPLACE_TARGET_RE, usize::MAX, template.as_ptr() as isize);
        start = editor(GET_TARGET_END, 0, 0) as usize;
    }
}

unsafe extern "C" fn show_panel() {
    let class = leaked_wide("STATIC");
    let name = leaked_wide("Sample panel");
    let module = leaked_wide("Sample.dll");
    let Some(handles) = HANDLES.get() else {
        return;
    };
    // SAFETY: every string is leaked, so it outlives the panel that refers to it.
    unsafe {
        let client = CreateWindowExW(
            0,
            class,
            name,
            WS_POPUP,
            0,
            0,
            100,
            100,
            handles.main,
            null_mut(),
            null_mut(),
            null(),
        );
        let data = DockData {
            client,
            name,
            dialog_id: 4,
            mask: 0,
            icon: null_mut(),
            extra: null(),
            float_rect: zeroed(),
            previous_container: 0,
            module,
        };
        host(DOCK_REGISTER, 0, &raw const data as isize);
        host(DOCK_SHOW, 0, client as isize);
        let found = host(DOCK_FIND_WINDOW, name as usize, module as isize) == client as isize;
        let adopted = GetParent(client) != handles.main;
        let shown = IsWindowVisible(client) != 0;
        host(DOCK_HIDE, 0, client as isize);
        let hidden = IsWindowVisible(client) == 0;
        append(&format!("{found} {adopted} {shown} {hidden}"));
    }
    if let Some(items) = ITEMS.get() {
        // SAFETY: the array holds `items.1` commands and the panel command is the last but one.
        let id = unsafe { (*items.0.add(items.1 as usize - 2)).id };
        host(SET_MENU_ITEM_CHECK, id as usize, 1);
    }
}

unsafe extern "C" fn append_in_background() {
    let call = direct();
    thread::spawn(move || {
        let text = b"from a thread";
        call(APPEND_TEXT, text.len(), text.as_ptr() as isize);
    });
}

fn command(name: &str, function: Option<unsafe extern "C" fn()>, key: u8) -> CommandItem {
    let mut label = [0u16; 64];
    for (slot, unit) in label.iter_mut().zip(name.encode_utf16().take(63)) {
        *slot = unit;
    }
    let shortcut = if key == 0 {
        null_mut()
    } else {
        Box::into_raw(Box::new(ShortcutKey {
            ctrl: 1,
            alt: 1,
            shift: 0,
            key,
        }))
    };
    CommandItem {
        name: label,
        function,
        id: 0,
        checked: 0,
        shortcut,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn setInfo(handles: Handles) {
    let _ = HANDLES.set(handles);
}

#[unsafe(no_mangle)]
pub extern "C" fn getName() -> *const u16 {
    static NAME: OnceLock<usize> = OnceLock::new();
    *NAME.get_or_init(|| leaked_wide("Sample") as usize) as *const u16
}

/// # Safety
/// `count` must point to a writable integer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getFuncsArray(count: *mut i32) -> *mut CommandItem {
    let items = ITEMS.get_or_init(|| {
        let items = vec![
            command("Insert text", Some(insert_text), b'K'),
            command("Upper case", Some(upper_case), 0),
            command("Append path", Some(append_path), 0),
            command("-", None, 0),
            command("Swap pairs", Some(swap_pairs), 0),
            command("Show panel", Some(show_panel), 0),
            command("Append in background", Some(append_in_background), 0),
        ];
        let count = items.len() as i32;
        Items(Box::leak(items.into_boxed_slice()).as_mut_ptr(), count)
    });
    // SAFETY: the host passes a valid pointer.
    unsafe { *count = items.1 };
    items.0
}

/// # Safety
/// `notification` must point to a valid notification structure.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn beNotified(notification: *mut Notification) {
    // SAFETY: the host passes a valid pointer.
    if unsafe { (*notification).header.code } == NOTIFY_FILE_BEFORE_SAVE {
        append("\n");
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn messageProc(_message: u32, _wparam: usize, _lparam: isize) -> isize {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn isUnicode() -> i32 {
    1
}
