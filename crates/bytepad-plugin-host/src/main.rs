#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod native;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    native::run()
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("bytepad-plugin-host only runs on Windows or through a Windows compatibility layer");
    std::process::ExitCode::FAILURE
}
