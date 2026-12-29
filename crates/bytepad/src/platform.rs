use std::{
    io::{self, Write},
    path::Path,
    process::Command,
};

pub fn clipboard_text() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

pub fn clipboard_html() -> Option<String> {
    arboard::Clipboard::new().ok()?.get().html().ok()
}

pub fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(bytes)
}

pub fn set_read_only(path: &Path, read_only: bool) -> io::Result<()> {
    let mut permissions = std::fs::metadata(path)?.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = permissions.mode();
        permissions.set_mode(if read_only { mode & !0o222 } else { mode | 0o200 });
    }
    #[cfg(not(unix))]
    permissions.set_readonly(read_only);
    std::fs::set_permissions(path, permissions)
}

pub fn quote(value: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-:\\".contains(c);
    if cfg!(windows) {
        if value.chars().all(plain) {
            value.to_owned()
        } else {
            format!("\"{}\"", value.replace('"', ""))
        }
    } else if !value.is_empty() && value.chars().all(|c| plain(c) && c != '\\') {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', r"'\''"))
    }
}

pub fn run_shell(command: &str, directory: Option<&Path>) -> io::Result<()> {
    let mut process;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        process = Command::new("cmd");
        process.raw_arg(format!("/C \"{command}\""));
    }
    #[cfg(not(windows))]
    {
        process = Command::new("sh");
        process.args(["-c", command]);
    }
    if let Some(directory) = directory {
        process.current_dir(directory);
    }
    detach(process)
}

fn detach(mut process: Command) -> io::Result<()> {
    let mut child = process.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub fn open_terminal(directory: &Path) -> io::Result<()> {
    let start = |program: &str, arguments: &[&str]| {
        let mut process = Command::new(program);
        process.args(arguments).current_dir(directory);
        detach(process)
    };
    if cfg!(windows) {
        return start("wt", &["-d", "."]).or_else(|_| start("cmd", &["/C", "start", "cmd"]));
    }
    if cfg!(target_os = "macos") {
        return start("open", &["-a", "Terminal", "."]);
    }
    let preferred = std::env::var("TERMINAL").unwrap_or_default();
    let known = [
        "xdg-terminal-exec",
        "ptyxis",
        "kgx",
        "gnome-terminal",
        "konsole",
        "xfce4-terminal",
        "alacritty",
        "kitty",
        "foot",
        "xterm",
    ];
    std::iter::once(preferred.as_str())
        .chain(known)
        .filter(|name| !name.is_empty())
        .find_map(|name| start(name, &[]).ok())
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn quoting_blocks_injection() {
        assert_eq!(quote("/tmp/a.txt"), "/tmp/a.txt");
        assert_eq!(quote("a b"), "'a b'");
        assert_eq!(quote("a'; rm x"), r"'a'\''; rm x'");
        assert_eq!(quote("$(id)"), "'$(id)'");
    }
}

pub fn executable() -> std::io::Result<std::path::PathBuf> {
    match std::env::var_os("APPIMAGE") {
        Some(image) if cfg!(target_os = "linux") => Ok(image.into()),
        _ => std::env::current_exe(),
    }
}

pub fn restore_library_path() {
    let Some(original) = std::env::var_os("BYTEPAD_HOST_LIBRARY_PATH") else {
        return;
    };
    // SAFETY: called first in `main`, before any other thread exists.
    unsafe {
        std::env::remove_var("BYTEPAD_HOST_LIBRARY_PATH");
        if original.is_empty() {
            std::env::remove_var("LD_LIBRARY_PATH");
        } else {
            std::env::set_var("LD_LIBRARY_PATH", original);
        }
    }
}
