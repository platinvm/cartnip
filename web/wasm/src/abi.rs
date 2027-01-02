//! The functions that JavaScript calls. Everything here runs on the one thread of a web worker.
#![cfg(target_arch = "wasm32")]

use crate::{answer, tree::Rom, Cached};
use std::cell::RefCell;

#[link(wasm_import_module = "page")]
extern "C" {
    /// Fills `len` bytes at `to` with those at `offset` of the ROM. Gives 0 if it cannot.
    fn read(offset: f64, to: *mut u8, len: usize) -> u32;
}

thread_local! {
    static ROM: RefCell<Option<Rom>> = const { RefCell::new(None) };
    static REQUEST: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static ANSWER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Takes a ROM of `size` bytes, in place of the one before.
#[no_mangle]
pub extern "C" fn open(size: f64) {
    let source = Cached::new(size as u64, |offset, buf: &mut [u8]| {
        // SAFETY: the page writes `buf.len()` bytes at `buf`, and nothing else runs meanwhile.
        unsafe { read(offset as f64, buf.as_mut_ptr(), buf.len()) != 0 }
    });
    ROM.set(Some(Rom::new(source)));
}

/// Where the page writes a request of `len` bytes.
#[no_mangle]
pub extern "C" fn request(len: usize) -> *mut u8 {
    REQUEST.with_borrow_mut(|r| {
        r.clear();
        r.resize(len, 0);
        r.as_mut_ptr()
    })
}

/// Answers the request. Gives 1 if all went well, and 0 if the answer is a message of what went wrong.
#[no_mangle]
pub extern "C" fn run() -> u32 {
    let request = REQUEST.with_borrow(|r| String::from_utf8_lossy(r).into_owned());
    let result = ROM.with_borrow(|rom| match rom {
        Some(rom) => answer(rom, &request).map_err(|e| e.to_string()),
        None => Err("no ROM is open".into()),
    });
    let ok = result.is_ok();
    ANSWER.set(result.unwrap_or_else(String::into_bytes));
    ok.into()
}

/// Where the answer is, until the next request.
#[no_mangle]
pub extern "C" fn answer_at() -> *const u8 {
    ANSWER.with_borrow(|a| a.as_ptr())
}

/// How long the answer is.
#[no_mangle]
pub extern "C" fn answer_len() -> usize {
    ANSWER.with_borrow(Vec::len)
}
