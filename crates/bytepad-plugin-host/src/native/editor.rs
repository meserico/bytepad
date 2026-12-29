use bytepad_plugin_api::marshal::SciShape;
use bytepad_plugin_api::protocol::{Reply, Request, Target};
use bytepad_plugin_api::{ViewId, sci};

use super::abi::{FindRange, TextRange};
use super::bridge::call;
use super::memory::{c_bytes, counted_bytes, write_bytes};
use super::state::with;
use super::windows::{direct_function, direct_status_function};

pub unsafe fn handle(view: ViewId, message: u32, wparam: usize, lparam: isize) -> isize {
    let request = Request {
        target: match view {
            ViewId::Main => Target::Main,
            ViewId::Second => Target::Second,
        },
        message,
        wparam: wparam as isize as i64,
        lparam: lparam as i64,
        ..Request::default()
    };
    let input = lparam as *const u8;
    let output = lparam as *mut u8;
    let wants_data = i64::from(lparam != 0);
    // SAFETY: each shape reads and writes exactly the memory that the documentation of its
    // messages requires the sender to provide.
    unsafe {
        match SciShape::of(message) {
            SciShape::Plain => call(request).value as isize,
            SciShape::TextIn => {
                let needs_text =
                    matches!(message, sci::REPLACE_SEL | sci::SET_TEXT | sci::INSERT_TEXT);
                if input.is_null() && needs_text {
                    return 0;
                }
                let text = c_bytes(input);
                call(Request { text, ..request }).value as isize
            }
            SciShape::CountedIn => {
                let text = counted_bytes(input, wparam as isize);
                call(Request { text, ..request }).value as isize
            }
            SciShape::TextOut { terminated } => {
                let reply = call(Request {
                    lparam: wants_data,
                    ..request
                });
                write_bytes(output, &reply.data, usize::from(terminated));
                reply.value as isize
            }
            SciShape::SizedOut => {
                let reply = call(Request {
                    lparam: wants_data,
                    ..request
                });
                if output.is_null() {
                    return reply.value as isize;
                }
                let data = &reply.data[..reply.data.len().min(wparam)];
                write_bytes(output, data, 1);
                if message == sci::GET_TEXT {
                    data.len() as isize
                } else {
                    reply.value as isize
                }
            }
            SciShape::Range { full, styled } => {
                let terminators = if styled { 2 } else { 1 };
                if input.is_null() {
                    return 0;
                }
                if full {
                    let range = (input as *const TextRange<isize>).read_unaligned();
                    copy_range(
                        request,
                        (range.start as i64, range.end as i64),
                        range.text,
                        terminators,
                    )
                } else {
                    let range = (input as *const TextRange<i32>).read_unaligned();
                    copy_range(
                        request,
                        (range.start.into(), range.end.into()),
                        range.text,
                        terminators,
                    )
                }
            }
            SciShape::Find { .. } if input.is_null() => -1,
            SciShape::Find { full: true } => {
                let target = output as *mut FindRange<isize>;
                let mut range = target.read_unaligned();
                let bounds = (range.start as i64, range.end as i64);
                let reply = find(request, bounds, range.text);
                if reply.value >= 0 {
                    range.found_start = reply.range.0 as isize;
                    range.found_end = reply.range.1 as isize;
                    target.write_unaligned(range);
                }
                reply.value as isize
            }
            SciShape::Find { full: false } => {
                let target = output as *mut FindRange<i32>;
                let mut range = target.read_unaligned();
                let bounds = (range.start.into(), range.end.into());
                let reply = find(request, bounds, range.text);
                if reply.value >= 0 {
                    range.found_start = reply.range.0 as i32;
                    range.found_end = reply.range.1 as i32;
                    target.write_unaligned(range);
                }
                reply.value as isize
            }
            SciShape::KeyIn => {
                let text = c_bytes(wparam as *const u8);
                call(Request { text, ..request }).value as isize
            }
            SciShape::PairIn => {
                let text = c_bytes(wparam as *const u8);
                let extra = vec![c_bytes(input)];
                call(Request {
                    text,
                    extra,
                    ..request
                })
                .value as isize
            }
            SciShape::KeyOut => {
                let reply = call(Request {
                    text: c_bytes(wparam as *const u8),
                    lparam: wants_data,
                    ..request
                });
                write_bytes(output, &reply.data, 1);
                reply.value as isize
            }
            SciShape::CharacterPointer => document_pointer(view, request).0 as isize,
            SciShape::RangePointer => {
                let (pointer, length) = document_pointer(view, request);
                pointer.add(wparam.min(length)) as isize
            }
            SciShape::DirectFunction => direct_function as *const () as isize,
            SciShape::DirectStatusFunction => direct_status_function as *const () as isize,
            SciShape::DirectPointer => with(|state| state.editors[view.index()].get()) as isize,
        }
    }
}

unsafe fn copy_range(
    request: Request,
    range: (i64, i64),
    output: *mut u8,
    terminators: usize,
) -> isize {
    let reply = call(Request { range, ..request });
    // SAFETY: the sender provides room for the range and its terminators.
    unsafe { write_bytes(output, &reply.data, terminators) };
    reply.value as isize
}

unsafe fn find(request: Request, range: (i64, i64), text: *const u8) -> Reply {
    // SAFETY: the sender provides a zero-terminated search text.
    let text = unsafe { c_bytes(text) };
    call(Request {
        range,
        text,
        ..request
    })
}

fn document_pointer(view: ViewId, request: Request) -> (*const u8, usize) {
    let known = with(|state| state.texts[view.index()].borrow().revision);
    let reply = call(Request {
        message: sci::GET_CHARACTER_POINTER,
        wparam: known,
        lparam: 0,
        ..request
    });
    with(|state| {
        let mut cache = state.texts[view.index()].borrow_mut();
        if reply.value != cache.revision || cache.bytes.is_empty() {
            cache.revision = reply.value;
            cache.bytes = reply.data;
            cache.bytes.push(0);
        }
        (cache.bytes.as_ptr(), cache.bytes.len() - 1)
    })
}

pub fn forget_text() {
    with(|state| {
        for cache in &state.texts {
            *cache.borrow_mut() = Default::default();
        }
    });
}
