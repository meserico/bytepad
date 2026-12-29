use crate::{Editor, Event, Plugin, Request, Response};

pub fn allocate(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast()
}

fn take(pointer: *mut u8, len: usize) -> Vec<u8> {
    // SAFETY: the host only passes back a region it obtained from `allocate` with this exact length, once.
    unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(pointer, len)) }.into_vec()
}

fn give(bytes: Vec<u8>) -> u64 {
    let len = bytes.len() as u64;
    let pointer = Box::into_raw(bytes.into_boxed_slice()).cast::<u8>() as u64;
    pointer << 32 | len
}

pub fn dispatch<P: Plugin>(plugin: &mut P, pointer: *mut u8, len: usize) -> u64 {
    let outcome = serde_json::from_slice::<Event>(&take(pointer, len))
        .map_err(|e| e.to_string())
        .and_then(|event| plugin.on_event(event, &Editor::new()).map_err(|e| e.to_string()));
    match outcome {
        Ok(()) => 0,
        Err(message) => give(message.into_bytes()),
    }
}

#[cfg(target_arch = "wasm32")]
pub fn call(message: &Request) -> Response {
    #[link(wasm_import_module = "bytepad")]
    unsafe extern "C" {
        safe fn request(pointer: *const u8, len: u32) -> u64;
    }
    let bytes = match serde_json::to_vec(message) {
        Ok(bytes) => bytes,
        Err(error) => return Response::Failed(error.to_string()),
    };
    let packed = request(bytes.as_ptr(), bytes.len() as u32);
    let reply = take((packed >> 32) as usize as *mut u8, packed as u32 as usize);
    serde_json::from_slice(&reply).unwrap_or_else(|error| Response::Failed(error.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn call(_: &Request) -> Response {
    Response::Failed("plugins only run inside the editor".into())
}
