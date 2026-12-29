use std::mem::zeroed;
use std::ptr::{null, null_mut};

use bytepad_plugin_api::host_messages::dock;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_BTNFACE, GetSysColorBrush};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::NMHDR;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GCLP_HBRBACKGROUND, GWL_STYLE, GetClientRect,
    GetSystemMetrics, GetWindowLongPtrW, ICON_SMALL, MoveWindow, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE,
    SW_SHOW, SendMessageW, SetClassLongPtrW, SetForegroundWindow, SetParent, SetWindowLongPtrW,
    SetWindowTextW, ShowWindow, WM_CLOSE, WM_NOTIFY, WM_SETFOCUS, WM_SETICON, WM_SIZE, WS_CAPTION,
    WS_CHILD, WS_EX_CONTROLPARENT, WS_EX_TOOLWINDOW, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

use super::abi::DockData;
use super::memory::{wide, wide_text};
use super::state::{main_window, with};
use super::windows;

const CLASS: &str = "BytePadPluginPanel";
const HAS_TAB_ICON: u32 = 1;
const HAS_EXTRA_TEXT: u32 = 4;
const FLOATING_CONTAINER: u32 = 4;
const WIDTH: i32 = 420;
const HEIGHT: i32 = 560;

pub struct Dock {
    data: DockData,
    frame: HWND,
}

impl Dock {
    pub fn client(&self) -> HWND {
        self.data.client
    }

    fn name(&self) -> String {
        // SAFETY: a registered plugin keeps its panel strings alive until it is unloaded.
        unsafe { wide_text(self.data.name) }
    }

    fn module(&self) -> String {
        // SAFETY: a registered plugin keeps its panel strings alive until it is unloaded.
        unsafe { wide_text(self.data.module) }
    }

    fn title(&self) -> String {
        let name = self.name();
        if self.data.mask & HAS_EXTRA_TEXT == 0 {
            return name;
        }
        // SAFETY: a registered plugin keeps its panel strings alive until it is unloaded.
        match unsafe { wide_text(self.data.extra) } {
            extra if extra.is_empty() => name,
            extra => format!("{name} - {extra}"),
        }
    }
}

pub fn register_class() -> bool {
    windows::register_class(CLASS, Some(frame_procedure))
}

fn frame_of(client: HWND) -> Option<HWND> {
    with(|state| {
        let docks = state.docks.borrow();
        docks
            .iter()
            .find(|dock| dock.data.client == client)
            .map(|dock| dock.frame)
    })
}

fn client_of(frame: HWND) -> Option<HWND> {
    with(|state| {
        let docks = state.docks.borrow();
        docks
            .iter()
            .find(|dock| dock.frame == frame)
            .map(|dock| dock.data.client)
    })
}

pub fn register(data: DockData) {
    if data.client.is_null() || frame_of(data.client).is_some() {
        return;
    }
    let class = wide(CLASS);
    // SAFETY: the client window belongs to this process and the strings outlive the calls.
    let frame = unsafe {
        let left = (GetSystemMetrics(SM_CXSCREEN) - WIDTH) * 3 / 4;
        let top = (GetSystemMetrics(SM_CYSCREEN) - HEIGHT) / 3;
        let frame = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT,
            class.as_ptr(),
            null(),
            WS_POPUP | WS_CAPTION | WS_THICKFRAME | WS_SYSMENU,
            left.max(0),
            top.max(0),
            WIDTH,
            HEIGHT,
            main_window(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        if frame.is_null() {
            return;
        }
        SetClassLongPtrW(
            frame,
            GCLP_HBRBACKGROUND,
            GetSysColorBrush(COLOR_BTNFACE) as _,
        );
        let style = GetWindowLongPtrW(data.client, GWL_STYLE) as u32;
        let style = style & !(WS_POPUP | WS_CAPTION | WS_THICKFRAME | WS_SYSMENU) | WS_CHILD;
        SetWindowLongPtrW(data.client, GWL_STYLE, style as i32 as _);
        SetParent(data.client, frame);
        if data.mask & HAS_TAB_ICON != 0 && !data.icon.is_null() {
            SendMessageW(frame, WM_SETICON, ICON_SMALL as usize, data.icon as isize);
        }
        frame
    };
    with(|state| state.docks.borrow_mut().push(Dock { data, frame }));
    update_title(data.client);
    fit_client(frame, data.client);
    send_notification(data.client, dock::FLOAT | FLOATING_CONTAINER << 16);
}

pub fn set_visible(client: HWND, visible: bool) -> isize {
    // SAFETY: the calls accept any window handle.
    unsafe {
        let Some(frame) = frame_of(client) else {
            ShowWindow(client, if visible { SW_SHOW } else { SW_HIDE });
            return 1;
        };
        if visible {
            fit_client(frame, client);
            ShowWindow(client, SW_SHOW);
            ShowWindow(frame, SW_SHOW);
            SetForegroundWindow(frame);
            send_notification(client, dock::SWITCH_IN);
        } else {
            ShowWindow(frame, SW_HIDE);
            ShowWindow(client, SW_HIDE);
            send_notification(client, dock::SWITCH_OFF);
        }
    }
    1
}

pub fn update_title(client: HWND) -> isize {
    let found = with(|state| {
        let docks = state.docks.borrow();
        docks
            .iter()
            .find(|dock| dock.data.client == client)
            .map(|dock| (dock.frame, wide(&dock.title())))
    });
    if let Some((frame, title)) = found {
        // SAFETY: the title is zero terminated and outlives the call.
        unsafe { SetWindowTextW(frame, title.as_ptr()) };
    }
    1
}

pub fn find(name: Option<&str>, module: Option<&str>) -> Option<HWND> {
    let same = |wanted: Option<&str>, actual: String| {
        wanted.is_none_or(|wanted| wanted.to_lowercase() == actual.to_lowercase())
    };
    with(|state| {
        let docks = state.docks.borrow();
        docks
            .iter()
            .find(|dock| same(name, dock.name()) && same(module, dock.module()))
            .map(Dock::client)
    })
}

fn fit_client(frame: HWND, client: HWND) {
    // SAFETY: both handles belong to this process and the rectangle is owned by this frame.
    unsafe {
        let mut area: RECT = zeroed();
        GetClientRect(frame, &mut area);
        MoveWindow(client, 0, 0, area.right, area.bottom, 1);
    }
}

fn send_notification(client: HWND, code: u32) -> isize {
    let header = NMHDR {
        hwndFrom: main_window(),
        idFrom: 0,
        code,
    };
    // SAFETY: the header outlives the synchronous call.
    unsafe { SendMessageW(client, WM_NOTIFY, 0, &raw const header as isize) }
}

unsafe extern "system" fn frame_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(client) = client_of(window) {
        match message {
            WM_SIZE => {
                fit_client(window, client);
                return 0;
            }
            WM_SETFOCUS => {
                // SAFETY: the call accepts any window handle.
                unsafe { SetFocus(client) };
                return 0;
            }
            WM_CLOSE => {
                send_notification(client, dock::CLOSE);
                set_visible(client, false);
                return 0;
            }
            _ => {}
        }
    }
    // SAFETY: the arguments are forwarded unchanged.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
