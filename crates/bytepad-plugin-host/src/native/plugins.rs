use std::cell::Cell;
use std::ffi::{CStr, c_void};
use std::fs::{self, File};
use std::mem::{transmute_copy, zeroed};
use std::path::{Path, PathBuf, absolute};
use std::ptr::{null, null_mut};
use std::rc::Rc;

use bytepad_plugin_api::notification::{NativeNotification, NotificationSource};
use bytepad_plugin_api::pe::{Machine, read_machine};
use bytepad_plugin_api::protocol::{
    HostMessage, LoadFailure, PluginCommand, PluginInfo, Setup, Shortcut,
};
use bytepad_plugin_api::{CommandId, host_messages as msg};
use windows_sys::Win32::Foundation::{FreeLibrary, GetLastError, HMODULE};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
    LoadLibraryExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CheckMenuItem, CreatePopupMenu, GetMenuState, HMENU, MF_BYCOMMAND, MF_CHECKED,
    MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
};

use super::abi::{
    CommandFunction, GetCommands, GetName, Handles, IsUnicode, MessageProcedure, Notification,
    Notified, SetInfo,
};
use super::memory::{wide, wide_text};
use super::state::with;
use super::{bridge, editor};

struct Command {
    id: i32,
    function: CommandFunction,
    checked: Cell<bool>,
    shortcut: Cell<Option<Shortcut>>,
}

pub struct Plugin {
    file: String,
    commands: Vec<Command>,
    notified: Notified,
    message_procedure: MessageProcedure,
}

fn plugins() -> Vec<Rc<Plugin>> {
    with(|state| state.plugins.borrow().clone())
}

fn with_command<T>(id: i32, action: impl FnOnce(&Command) -> T) -> Option<T> {
    let plugins = plugins();
    let mut commands = plugins.iter().flat_map(|plugin| &plugin.commands);
    commands.find(|command| command.id == id).map(action)
}

fn libraries(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .filter_map(|entry| {
            let mut name = entry.file_name();
            name.push(".dll");
            let path = entry.path().join(name);
            path.is_file().then_some(path)
        })
        .collect();
    found.sort();
    found
}

pub fn load_all(setup: &Setup) {
    let Ok(directory) = absolute(&setup.plugins_dir) else {
        return;
    };
    for path in libraries(&directory) {
        let file = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if setup
            .disabled
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&file))
        {
            continue;
        }
        bridge::send(&HostMessage::Loading { file: file.clone() });
        bridge::send(&match load(&path, &file) {
            Ok(info) => HostMessage::Loaded(info),
            Err(reason) => HostMessage::LoadFailed { file, reason },
        });
    }
}

struct Library(HMODULE);

impl Library {
    fn open(path: &Path) -> Result<Self, LoadFailure> {
        let path = wide(&path.to_string_lossy());
        let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS;
        // SAFETY: the path is zero terminated and outlives the call.
        unsafe {
            let module = LoadLibraryExW(path.as_ptr(), null_mut(), flags);
            if module.is_null() {
                Err(LoadFailure::System(GetLastError()))
            } else {
                Ok(Self(module))
            }
        }
    }

    unsafe fn export<T: Copy>(&self, name: &CStr) -> Result<T, LoadFailure> {
        // SAFETY: the caller names the function type that the export documents.
        unsafe {
            GetProcAddress(self.0, name.as_ptr().cast())
                .map(|function| transmute_copy(&function))
                .ok_or_else(|| LoadFailure::MissingExport(name.to_string_lossy().into_owned()))
        }
    }
}

fn check_machine(path: &Path) -> Result<(), LoadFailure> {
    let machine = File::open(path)
        .and_then(|mut file| read_machine(&mut file))
        .map_err(|error| LoadFailure::System(error.raw_os_error().unwrap_or(0) as u32))?;
    match machine {
        None => Err(LoadFailure::NotALibrary),
        Some(found) if found != Machine::HOST => Err(LoadFailure::WrongArchitecture {
            expected: Machine::HOST,
            found,
        }),
        Some(_) => Ok(()),
    }
}

fn load(path: &Path, file: &str) -> Result<PluginInfo, LoadFailure> {
    check_machine(path)?;
    let library = Library::open(path)?;
    initialise(&library, path, file).inspect_err(|_| {
        // SAFETY: a rejected library registered nothing with this process.
        unsafe { FreeLibrary(library.0) };
    })
}

fn initialise(library: &Library, path: &Path, file: &str) -> Result<PluginInfo, LoadFailure> {
    // SAFETY: the exports have the documented signatures and the returned command array stays
    // valid for the life of the library, which is never unloaded after a successful load.
    unsafe {
        let is_unicode: IsUnicode = library
            .export(c"isUnicode")
            .map_err(|_| LoadFailure::NotUnicode)?;
        if is_unicode() == 0 {
            return Err(LoadFailure::NotUnicode);
        }
        let set_info: SetInfo = library.export(c"setInfo")?;
        let get_name: GetName = library.export(c"getName")?;
        let notified: Notified = library.export(c"beNotified")?;
        let message_procedure: MessageProcedure = library.export(c"messageProc")?;
        let get_commands: GetCommands = library.export(c"getFuncsArray")?;
        let name = wide_text(get_name());
        set_info(with(|state| Handles {
            main: state.main.get(),
            first_editor: state.editors[0].get(),
            second_editor: state.editors[1].get(),
        }));
        let mut count = 0;
        let items = get_commands(&mut count);
        let count = usize::try_from(count).unwrap_or(0);
        if items.is_null() || count == 0 {
            return Err(LoadFailure::NoCommands);
        }
        let menu = CreatePopupMenu();
        let title = wide(&name);
        let plugin_menu = with(|state| state.plugin_menu.get());
        AppendMenuW(plugin_menu, MF_POPUP, menu as usize, title.as_ptr());
        let mut next = next_command_id();
        let mut commands = Vec::new();
        let mut described = Vec::new();
        for index in 0..count {
            let item = items.add(index);
            let Some(function) = (*item).function else {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                described.push(PluginCommand {
                    separator: true,
                    ..PluginCommand::default()
                });
                continue;
            };
            if next > msg::PLUGIN_COMMAND_LAST {
                break;
            }
            let label = String::from_utf16_lossy(
                (*item).name.split(|&unit| unit == 0).next().unwrap_or(&[]),
            );
            let checked = (*item).checked != 0;
            let shortcut = (*item)
                .shortcut
                .as_ref()
                .filter(|shortcut| shortcut.key != 0)
                .map(|shortcut| Shortcut {
                    ctrl: shortcut.ctrl != 0,
                    alt: shortcut.alt != 0,
                    shift: shortcut.shift != 0,
                    key: shortcut.key,
                });
            (*item).id = next;
            append_item(menu, next, &label, checked);
            commands.push(Command {
                id: next,
                function,
                checked: Cell::new(checked),
                shortcut: Cell::new(shortcut),
            });
            described.push(PluginCommand {
                id: CommandId(next),
                name: label,
                shortcut,
                checked,
                separator: false,
            });
            next += 1;
        }
        let plugin = Rc::new(Plugin {
            file: file.to_owned(),
            commands,
            notified,
            message_procedure,
        });
        with(|state| state.plugins.borrow_mut().push(plugin));
        Ok(PluginInfo {
            file: file.to_owned(),
            name,
            version: file_version(path),
            commands: described,
        })
    }
}

fn next_command_id() -> i32 {
    let used: usize = plugins().iter().map(|plugin| plugin.commands.len()).sum();
    msg::PLUGIN_COMMAND_FIRST + used as i32
}

fn append_item(menu: HMENU, id: i32, label: &str, checked: bool) {
    let label = wide(label);
    let state = if checked { MF_CHECKED } else { MF_UNCHECKED };
    // SAFETY: the label is zero terminated and copied by the call.
    unsafe { AppendMenuW(menu, MF_STRING | state, id as usize, label.as_ptr()) };
}

fn file_version(path: &Path) -> Option<String> {
    let path = wide(&path.to_string_lossy());
    // SAFETY: the buffer has the size reported by the system and the fixed block is copied out
    // before the buffer is dropped.
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
        if size == 0 {
            return None;
        }
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, buffer.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut block: *mut c_void = null_mut();
        let mut length = 0;
        let root = wide("\\");
        let found = VerQueryValueW(
            buffer.as_ptr().cast(),
            root.as_ptr(),
            &mut block,
            &mut length,
        );
        if found == 0 || (length as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let info = block.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        let (high, low) = (info.dwFileVersionMS, info.dwFileVersionLS);
        Some(format!(
            "{}.{}.{}.{}",
            high >> 16,
            high & 0xffff,
            low >> 16,
            low & 0xffff
        ))
    }
}

pub fn run_command(id: i32) {
    if let Some(function) = with_command(id, |command| command.function) {
        // SAFETY: the function belongs to a library that stays loaded.
        unsafe { function() };
        publish_menu_checks();
    }
}

fn publish_menu_checks() {
    let menu = with(|state| state.plugin_menu.get());
    for plugin in plugins() {
        for command in &plugin.commands {
            // SAFETY: the menu belongs to this thread; missing items return an error value.
            let state = unsafe { GetMenuState(menu, command.id as u32, MF_BYCOMMAND) };
            let checked = state & MF_CHECKED != 0;
            if state != u32::MAX && command.checked.replace(checked) != checked {
                bridge::send(&HostMessage::MenuChecked {
                    id: CommandId(command.id),
                    checked,
                });
            }
        }
    }
}

pub fn check_menu_item(id: i32, checked: bool) {
    let menu = with(|state| state.plugin_menu.get());
    let flag = if checked { MF_CHECKED } else { MF_UNCHECKED };
    // SAFETY: the menu belongs to this thread; missing items are ignored.
    unsafe { CheckMenuItem(menu, id as u32, MF_BYCOMMAND | flag) };
    let previous = with_command(id, |command| command.checked.replace(checked));
    if previous.is_some_and(|previous| previous != checked) {
        bridge::send(&HostMessage::MenuChecked {
            id: CommandId(id),
            checked,
        });
    }
}

pub fn shortcut(id: i32) -> Option<Shortcut> {
    with_command(id, |command| command.shortcut.get()).flatten()
}

pub fn remove_shortcut(id: i32) -> bool {
    let removed = with_command(id, |command| command.shortcut.take()).is_some();
    if removed {
        bridge::send(&HostMessage::ShortcutRemoved { id: CommandId(id) });
    }
    removed
}

pub fn broadcast(message: u32, wparam: usize, lparam: isize) {
    for plugin in plugins() {
        // SAFETY: the function belongs to a library that stays loaded.
        unsafe { (plugin.message_procedure)(message, wparam, lparam) };
    }
}

pub fn relay(module: &str, message: u32, wparam: usize, lparam: isize) -> bool {
    let target = plugins().into_iter().find(|plugin| plugin.file == module);
    if let Some(plugin) = &target {
        // SAFETY: the function belongs to a library that stays loaded and the arguments come
        // from the sending plugin.
        unsafe { (plugin.message_procedure)(message, wparam, lparam) };
    }
    target.is_some()
}

pub fn finish() {
    notify(&NativeNotification {
        code: msg::notify::SHUTDOWN,
        ..NativeNotification::default()
    });
}

pub fn notify(native: &NativeNotification) {
    if with(|state| state.finished.get()) {
        return;
    }
    let is_host = native.source == NotificationSource::Host;
    if is_host && native.code == msg::notify::SHUTDOWN {
        with(|state| state.finished.set(true));
    }
    if is_host && native.code == msg::notify::BUFFER_ACTIVATED {
        editor::forget_text();
    }
    let mut text = native.text.clone();
    if let Some(text) = &mut text {
        text.push(0);
    }
    let command_line = (is_host && native.code == msg::notify::COMMAND_LINE).then(|| {
        wide(&String::from_utf8_lossy(
            native.text.as_deref().unwrap_or(&[]),
        ))
    });
    let window = with(|state| match native.source {
        NotificationSource::Host => state.main.get(),
        NotificationSource::Main => state.editors[0].get(),
        NotificationSource::Second => state.editors[1].get(),
        NotificationSource::Buffer => native.origin as usize as _,
    });
    for plugin in plugins() {
        // SAFETY: every pointer in the structure outlives the synchronous call, and an all-zero
        // notification is a valid value.
        unsafe {
            let mut notification = Notification {
                position: native.position as isize,
                ch: native.ch,
                modifiers: native.modifiers,
                modification: native.modification,
                length: native.length as isize,
                lines_added: native.lines_added as isize,
                line: native.line as isize,
                margin: native.margin,
                list_type: native.list_type,
                updated: native.updated,
                text: text.as_ref().map_or(null(), |text| text.as_ptr().cast()),
                ..zeroed()
            };
            notification.header.hwndFrom = window;
            notification.header.idFrom = command_line
                .as_ref()
                .map_or(native.id as usize, |line| line.as_ptr() as usize);
            notification.header.code = native.code;
            (plugin.notified)(&mut notification);
        }
    }
}
