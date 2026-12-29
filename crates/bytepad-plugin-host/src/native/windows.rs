use std::mem::zeroed;
use std::ptr::{null, null_mut};

use bytepad_plugin_api::ViewId;
use bytepad_plugin_api::marshal::{is_host_message, is_sci_message};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateMenu, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DispatchMessageW,
    GetMessageW, GetSystemMetrics, GetWindowThreadProcessId, IsDialogMessageW, IsWindow, MF_POPUP,
    PostQuitMessage, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SendMessageW, TranslateMessage,
    WM_APP, WM_CLOSE, WM_COMMAND, WNDCLASSW, WNDPROC, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

use super::memory::wide;
use super::state::with;
use super::{bridge, docking, editor, host};

pub const WM_INBOX: u32 = WM_APP + 1;

const MAIN_CLASS: &str = "BytePadPluginHost";
const EDITOR_CLASS: &str = "Scintilla";

pub fn register_class(name: &str, procedure: WNDPROC) -> bool {
    let name = wide(name);
    // SAFETY: the class structure is fully initialised and the name outlives the call.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: procedure,
            hInstance: GetModuleHandleW(null()),
            lpszClassName: name.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&class) != 0
    }
}

pub fn create() -> bool {
    if !register_class(MAIN_CLASS, Some(main_procedure))
        || !register_class(EDITOR_CLASS, Some(editor_procedure))
        || !docking::register_class()
    {
        return false;
    }
    let (main_class, editor_class) = (wide(MAIN_CLASS), wide(EDITOR_CLASS));
    let title = wide("BytePad");
    let menu_title = wide("Plugins");
    // SAFETY: every string outlives the calls and the handles belong to this thread.
    unsafe {
        let instance = GetModuleHandleW(null());
        let main_menu = CreateMenu();
        let plugin_menu = CreatePopupMenu();
        AppendMenuW(
            main_menu,
            MF_POPUP,
            plugin_menu as usize,
            menu_title.as_ptr(),
        );
        let (width, height) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let main = CreateWindowExW(
            0,
            main_class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            width / 6,
            height / 6,
            width * 2 / 3,
            height * 2 / 3,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if main.is_null() {
            return false;
        }
        let editors = [WS_CHILD | WS_VISIBLE, WS_CHILD].map(|style| {
            CreateWindowExW(
                0,
                editor_class.as_ptr(),
                null(),
                style,
                0,
                0,
                width / 2,
                height / 2,
                main,
                null_mut(),
                instance,
                null(),
            )
        });
        with(|state| {
            state.main.set(main);
            state.main_menu.set(main_menu);
            state.plugin_menu.set(plugin_menu);
            for (slot, window) in state.editors.iter().zip(editors) {
                slot.set(window);
            }
        });
        editors.iter().all(|window| !window.is_null())
    }
}

pub fn pump() {
    // SAFETY: the message structure is owned by this frame and handles are validated by the system.
    unsafe {
        let mut message = zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            let handled = dialog_windows()
                .into_iter()
                .any(|dialog| IsDialogMessageW(dialog, &message) != 0);
            if !handled {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

fn dialog_windows() -> Vec<HWND> {
    with(|state| {
        let mut dialogs = state.dialogs.borrow_mut();
        // SAFETY: the call accepts any handle value.
        dialogs.retain(|&dialog| unsafe { IsWindow(dialog) } != 0);
        let docks = state.docks.borrow();
        dialogs
            .iter()
            .copied()
            .chain(docks.iter().map(|dock| dock.client()))
            .collect()
    })
}

pub fn quit() {
    // SAFETY: the call only posts a message to this thread.
    unsafe { PostQuitMessage(0) };
}

fn view_of(window: HWND) -> Option<ViewId> {
    ViewId::ALL
        .into_iter()
        .find(|view| with(|state| state.editors[view.index()].get()) == window)
}

unsafe extern "system" fn main_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_INBOX => {
            bridge::drain();
            0
        }
        WM_CLOSE => 0,
        WM_COMMAND if lparam == 0 => {
            host::menu_command((wparam & 0xffff) as i32);
            0
        }
        // SAFETY: the sender guarantees the pointers its message documents.
        message if is_host_message(message) => unsafe { host::handle(message, wparam, lparam) },
        // SAFETY: the arguments are forwarded unchanged.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

unsafe extern "system" fn editor_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match view_of(window) {
        // SAFETY: the sender guarantees the pointers its message documents.
        Some(view) if is_sci_message(message) => unsafe {
            editor::handle(view, message, wparam, lparam)
        },
        // SAFETY: the arguments are forwarded unchanged.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

pub unsafe extern "C" fn direct_function(
    pointer: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    let window = pointer as HWND;
    // SAFETY: the pointer is the window handle handed out by this process. Calls from other
    // threads are marshalled to the owning thread by the system.
    unsafe {
        let owner = GetWindowThreadProcessId(window, null_mut());
        if owner == GetCurrentThreadId() {
            editor_procedure(window, message, wparam, lparam)
        } else {
            SendMessageW(window, message, wparam, lparam)
        }
    }
}

pub unsafe extern "C" fn direct_status_function(
    pointer: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    status: *mut i32,
) -> isize {
    // SAFETY: the caller guarantees the message arguments and a valid status pointer.
    unsafe {
        if !status.is_null() {
            *status = 0;
        }
        direct_function(pointer, message, wparam, lparam)
    }
}
