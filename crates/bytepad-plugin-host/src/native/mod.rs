mod abi;
mod bridge;
mod docking;
mod editor;
mod host;
mod memory;
mod plugins;
mod state;
mod windows;

use std::process::ExitCode;

use bytepad_plugin_api::host_messages as msg;
use bytepad_plugin_api::notification::NativeNotification;
use bytepad_plugin_api::pe::Machine;
use bytepad_plugin_api::protocol::{ClientMessage, HostMessage, PROTOCOL_VERSION};
use windows_sys::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode,
};

pub fn run() -> ExitCode {
    // SAFETY: the call only changes the error mode of this process.
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
    let Some(streams) = bridge::take_standard_streams() else {
        return ExitCode::FAILURE;
    };
    if !windows::create() {
        return ExitCode::FAILURE;
    }
    if !bridge::start(streams) {
        return ExitCode::FAILURE;
    }
    bridge::send(&HostMessage::Hello {
        version: PROTOCOL_VERSION,
        machine: Machine::HOST,
    });
    let Some(ClientMessage::Configure(setup)) = bridge::wait_message() else {
        return ExitCode::FAILURE;
    };
    plugins::load_all(&setup);
    plugins::notify(&NativeNotification {
        code: msg::notify::TOOLBAR_MODIFICATION,
        ..NativeNotification::default()
    });
    bridge::send(&HostMessage::Ready);
    windows::pump();
    ExitCode::SUCCESS
}
