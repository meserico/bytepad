use crate::app::jobs::{Message, Outbox};
use interprocess::local_socket::{
    GenericFilePath, GenericNamespaced, ListenerOptions, Name, NameType, Stream, ToFsName, ToNsName, prelude::*,
};
use std::{
    io::{self, Read, Write},
    path::Path,
    time::Duration,
};

const LIMIT: u64 = 1024 * 1024;

fn name(data: &Path) -> io::Result<Name<'static>> {
    if GenericNamespaced::is_supported() && cfg!(windows) {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for byte in data.as_os_str().as_encoded_bytes() {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
        return format!("bytepad-{hash:016x}").to_ns_name::<GenericNamespaced>();
    }
    data.join("instance.sock").to_fs_name::<GenericFilePath>()
}

pub fn forward(data: &Path, arguments: &[String]) -> bool {
    let attempt = || -> io::Result<()> {
        let mut stream = Stream::connect(name(data)?)?;
        stream.write_all(&serde_json::to_vec(arguments)?)?;
        stream.flush()
    };
    attempt().is_ok()
}

pub fn is_running(data: &Path) -> bool {
    name(data).and_then(Stream::connect).is_ok()
}

pub fn listen(data: &Path, outbox: Outbox) -> io::Result<()> {
    std::fs::create_dir_all(data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(data, std::fs::Permissions::from_mode(0o700))?;
        let _ = std::fs::remove_file(data.join("instance.sock"));
    }
    let listener = ListenerOptions::new().name(name(data)?).create_sync()?;
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };
            let mut bytes = Vec::new();
            if stream.take(LIMIT).read_to_end(&mut bytes).is_ok()
                && let Ok(arguments) = serde_json::from_slice::<Vec<String>>(&bytes)
            {
                outbox.send(Message::External(arguments));
            }
        }
    });
    Ok(())
}
