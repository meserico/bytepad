use std::ffi::c_char;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Controls::NMHDR;
use windows_sys::Win32::UI::WindowsAndMessaging::HICON;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Handles {
    pub main: HWND,
    pub first_editor: HWND,
    pub second_editor: HWND,
}

#[repr(C)]
pub struct ShortcutKey {
    pub ctrl: u8,
    pub alt: u8,
    pub shift: u8,
    pub key: u8,
}

pub type CommandFunction = unsafe extern "C" fn();

#[repr(C)]
pub struct CommandItem {
    pub name: [u16; 64],
    pub function: Option<CommandFunction>,
    pub id: i32,
    pub checked: u8,
    pub shortcut: *mut ShortcutKey,
}

pub type IsUnicode = unsafe extern "C" fn() -> i32;
pub type SetInfo = unsafe extern "C" fn(Handles);
pub type GetName = unsafe extern "C" fn() -> *const u16;
pub type GetCommands = unsafe extern "C" fn(*mut i32) -> *mut CommandItem;
pub type Notified = unsafe extern "C" fn(*mut Notification);
pub type MessageProcedure = unsafe extern "C" fn(u32, usize, isize) -> isize;

#[repr(C)]
pub struct Notification {
    pub header: NMHDR,
    pub position: isize,
    pub ch: i32,
    pub modifiers: i32,
    pub modification: i32,
    pub text: *const c_char,
    pub length: isize,
    pub lines_added: isize,
    pub message: i32,
    pub wparam: usize,
    pub lparam: isize,
    pub line: isize,
    pub fold_level_now: i32,
    pub fold_level_previous: i32,
    pub margin: i32,
    pub list_type: i32,
    pub x: i32,
    pub y: i32,
    pub token: i32,
    pub annotation_lines_added: isize,
    pub updated: i32,
    pub completion_method: i32,
    pub character_source: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TextRange<T> {
    pub start: T,
    pub end: T,
    pub text: *mut u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FindRange<T> {
    pub start: T,
    pub end: T,
    pub text: *const u8,
    pub found_start: T,
    pub found_end: T,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DockData {
    pub client: HWND,
    pub name: *const u16,
    pub dialog_id: i32,
    pub mask: u32,
    pub icon: HICON,
    pub extra: *const u16,
    pub float_rect: RECT,
    pub previous_container: i32,
    pub module: *const u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SessionData {
    pub path: *const u16,
    pub count: i32,
    pub files: *const *const u16,
}
