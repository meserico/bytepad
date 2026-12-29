use std::slice;

pub unsafe fn c_bytes(pointer: *const u8) -> Vec<u8> {
    if pointer.is_null() {
        return Vec::new();
    }
    // SAFETY: the caller guarantees a readable zero-terminated string.
    unsafe {
        let mut length = 0;
        while *pointer.add(length) != 0 {
            length += 1;
        }
        slice::from_raw_parts(pointer, length).to_vec()
    }
}

pub unsafe fn counted_bytes(pointer: *const u8, length: isize) -> Vec<u8> {
    match usize::try_from(length) {
        // SAFETY: a negative length means a zero-terminated string.
        Err(_) => unsafe { c_bytes(pointer) },
        Ok(_) if pointer.is_null() => Vec::new(),
        // SAFETY: the caller guarantees `length` readable bytes.
        Ok(length) => unsafe { slice::from_raw_parts(pointer, length).to_vec() },
    }
}

pub unsafe fn wide_text(pointer: *const u16) -> String {
    if pointer.is_null() {
        return String::new();
    }
    // SAFETY: the caller guarantees a readable zero-terminated wide string.
    unsafe {
        let mut length = 0;
        while pointer.add(length).read_unaligned() != 0 {
            length += 1;
        }
        let units: Vec<u16> = (0..length)
            .map(|index| pointer.add(index).read_unaligned())
            .collect();
        String::from_utf16_lossy(&units)
    }
}

pub unsafe fn write_bytes(pointer: *mut u8, bytes: &[u8], terminators: usize) {
    if pointer.is_null() {
        return;
    }
    // SAFETY: the caller guarantees room for the bytes and the terminators.
    unsafe {
        pointer.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        pointer.add(bytes.len()).write_bytes(0, terminators);
    }
}

pub unsafe fn write_wide(pointer: *mut u16, units: &[u16]) {
    if pointer.is_null() {
        return;
    }
    // SAFETY: the caller guarantees room for the units and one terminator.
    unsafe {
        for (index, unit) in units.iter().chain([&0]).enumerate() {
            pointer.add(index).write_unaligned(*unit);
        }
    }
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn utf16(bytes: &[u8]) -> Vec<u16> {
    String::from_utf8_lossy(bytes).encode_utf16().collect()
}
