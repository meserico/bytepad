use std::mem::size_of;

use bytepad_plugin_api::host_messages as msg;
use bytepad_plugin_api::marshal::{HostShape, OutResult};
use bytepad_plugin_api::protocol::{Reply, Request};
use windows_sys::Win32::UI::WindowsAndMessaging::WM_COMMAND;

use super::abi::{DockData, SessionData, ShortcutKey};
use super::bridge::call;
use super::memory::{utf16, wide_text, write_bytes, write_wide};
use super::state::with;
use super::{docking, plugins};

const WINDOWS_10: isize = 14;

pub fn menu_command(id: i32) {
    match id {
        msg::PLUGIN_COMMAND_FIRST..=msg::PLUGIN_COMMAND_LAST => plugins::run_command(id),
        msg::DYNAMIC_COMMAND_FIRST..=msg::DYNAMIC_COMMAND_LAST => {
            plugins::broadcast(WM_COMMAND, id as usize, 0);
        }
        _ => {
            call(Request {
                message: msg::MENU_COMMAND,
                lparam: id.into(),
                ..Request::default()
            });
        }
    }
}

pub unsafe fn handle(message: u32, wparam: usize, lparam: isize) -> isize {
    let request = Request {
        message,
        wparam: wparam as isize as i64,
        lparam: lparam as i64,
        ..Request::default()
    };
    let wide_output = lparam as *mut u16;
    // SAFETY: each shape reads and writes exactly the memory that the documentation of its
    // messages requires the sender to provide.
    unsafe {
        match HostShape::of(message) {
            HostShape::Local => local(message, wparam, lparam),
            HostShape::Plain if message == msg::MENU_COMMAND => {
                menu_command(lparam as i32);
                1
            }
            HostShape::Plain => call(request).value as isize,
            HostShape::WideIn => {
                let text = wide_text(lparam as *const u16).into_bytes();
                let value = call(Request { text, ..request }).value as isize;
                if message == msg::SAVE_CURRENT_SESSION && value != 0 {
                    return lparam;
                }
                value
            }
            HostShape::WidePairIn => {
                let text = wide_text(wparam as *const u16).into_bytes();
                let extra = vec![wide_text(lparam as *const u16).into_bytes()];
                call(Request {
                    text,
                    extra,
                    ..request
                })
                .value as isize
            }
            HostShape::SizedWideOut { queryable, result } => {
                if lparam == 0 && !queryable {
                    return 0;
                }
                let units = utf16(&call(request).data);
                if lparam == 0 {
                    return units.len() as isize;
                }
                let unchecked = wparam == 0 && !queryable;
                if !unchecked && units.len() >= wparam {
                    return 0;
                }
                write_wide(wide_output, &units);
                match result {
                    OutResult::Success => 1,
                    OutResult::Length => units.len() as isize,
                }
            }
            HostShape::SizedNarrowOut => {
                let data = call(request).data;
                if lparam != 0 {
                    if data.len() >= wparam {
                        return 0;
                    }
                    write_bytes(lparam as *mut u8, &data, 1);
                }
                data.len() as isize
            }
            HostShape::UnsizedWideOut => {
                let reply = call(request);
                if reply.value < 0 {
                    return reply.value as isize;
                }
                let units = utf16(&reply.data);
                write_wide(wide_output, &units);
                units.len() as isize
            }
            HostShape::IntOut { required } => {
                if lparam == 0 && required {
                    return 0;
                }
                let reply = call(request);
                if lparam != 0 {
                    (lparam as *mut i32).write_unaligned(reply.range.0 as i32);
                }
                reply.value as isize
            }
            HostShape::ColorsOut => {
                let reply = call(request);
                if lparam == 0 || reply.data.len() != wparam {
                    return 0;
                }
                write_bytes(lparam as *mut u8, &reply.data, 0);
                reply.value as isize
            }
            HostShape::FileNames => {
                if wparam == 0 {
                    return 0;
                }
                let reply = call(request);
                let count = usize::try_from(lparam).unwrap_or(0);
                write_names(wparam as *const *mut u16, &reply, count)
            }
            HostShape::SessionCount => {
                let text = wide_text(lparam as *const u16).into_bytes();
                let reply = call(Request { text, ..request });
                if wparam != 0 {
                    (wparam as *mut i32).write_unaligned(reply.range.0 as i32);
                }
                reply.value as isize
            }
            HostShape::SessionFiles => {
                let text = wide_text(lparam as *const u16).into_bytes();
                let reply = call(Request { text, ..request });
                if wparam == 0 || reply.range.0 == 0 {
                    return 0;
                }
                write_names(wparam as *const *mut u16, &reply, reply.items.len());
                1
            }
            HostShape::SaveSession => {
                if lparam == 0 {
                    return 0;
                }
                let session = (lparam as *const SessionData).read_unaligned();
                let count = usize::try_from(session.count).unwrap_or(0);
                let extra = (0..count)
                    .filter(|_| !session.files.is_null())
                    .map(|index| wide_text(session.files.add(index).read_unaligned()).into_bytes())
                    .collect();
                let reply = call(Request {
                    text: wide_text(session.path).into_bytes(),
                    extra,
                    ..request
                });
                if reply.value != 0 {
                    session.path as isize
                } else {
                    0
                }
            }
        }
    }
}

unsafe fn write_names(outputs: *const *mut u16, reply: &Reply, limit: usize) -> isize {
    let count = reply.items.len().min(limit);
    for (index, item) in reply.items.iter().take(count).enumerate() {
        // SAFETY: the sender provides `limit` pointers to buffers of the documented size.
        unsafe { write_wide(outputs.add(index).read_unaligned(), &utf16(item)) };
    }
    count as isize
}

unsafe fn local(message: u32, wparam: usize, lparam: isize) -> isize {
    let id = wparam as i32;
    // SAFETY: the sender guarantees the pointers its message documents.
    unsafe {
        match message {
            msg::MODELESS_DIALOG => {
                let window = lparam as _;
                with(|state| {
                    let mut dialogs = state.dialogs.borrow_mut();
                    let known = dialogs.contains(&window);
                    match wparam {
                        0 if !known => dialogs.push(window),
                        1 if known => dialogs.retain(|&other| other != window),
                        _ => return 0,
                    }
                    lparam
                })
            }
            msg::GET_MENU_HANDLE => with(|state| match wparam {
                0 => state.plugin_menu.get() as isize,
                1 => state.main_menu.get() as isize,
                _ => 0,
            }),
            msg::DOCK_REGISTER => {
                if lparam != 0 {
                    docking::register((lparam as *const DockData).read_unaligned());
                }
                1
            }
            msg::DOCK_SHOW => docking::set_visible(lparam as _, true),
            msg::DOCK_HIDE => docking::set_visible(lparam as _, false),
            msg::DOCK_UPDATE => docking::update_title(lparam as _),
            msg::DOCK_VIEW_OTHER_TAB => {
                if let Some(client) = docking::find(Some(&wide_text(lparam as *const u16)), None) {
                    docking::set_visible(client, true);
                }
                1
            }
            msg::DOCK_FIND_WINDOW => {
                if lparam == 0 {
                    return 0;
                }
                let name = (wparam != 0).then(|| wide_text(wparam as *const u16));
                let module = wide_text(lparam as *const u16);
                docking::find(name.as_deref(), Some(&module)).map_or(0, |window| window as isize)
            }
            msg::SET_MENU_ITEM_CHECK => {
                plugins::check_menu_item(id, lparam as i32 != 0);
                1
            }
            msg::MESSAGE_TO_PLUGIN => {
                if lparam == 0 {
                    return 0;
                }
                let module = wide_text(wparam as *const u16);
                isize::from(plugins::relay(&module, message, wparam, lparam))
            }
            msg::GET_SHORTCUT_BY_COMMAND => {
                let Some(shortcut) = plugins::shortcut(id).filter(|_| lparam != 0) else {
                    return 0;
                };
                debug_assert_eq!(size_of::<ShortcutKey>(), 4);
                (lparam as *mut ShortcutKey).write_unaligned(ShortcutKey {
                    ctrl: shortcut.ctrl.into(),
                    alt: shortcut.alt.into(),
                    shift: shortcut.shift.into(),
                    key: shortcut.key,
                });
                1
            }
            msg::REMOVE_SHORTCUT_BY_COMMAND => isize::from(plugins::remove_shortcut(id)),
            msg::GET_WINDOWS_VERSION => WINDOWS_10,
            msg::ADD_TOOLBAR_ICON | msg::ADD_TOOLBAR_ICON_DARK | msg::DESTROY_EDITOR => 1,
            _ => 0,
        }
    }
}
