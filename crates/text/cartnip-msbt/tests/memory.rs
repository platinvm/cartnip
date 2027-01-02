//! Small files that describe a lot must not cost a lot. Not tried on real files.
#![allow(unsafe_code)]

mod common;

use cartnip_msbt::MsbtExt;
use common::{file, lbl1, txt2_raw};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local!(static USED: Cell<(usize, usize)> = const { Cell::new((0, 0)) });

/// Tracks how much is allocated now, and the most there ever was.
struct Peak;

// SAFETY: forwards to the system allocator unchanged.
unsafe impl GlobalAlloc for Peak {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let (now, peak) = USED.get();
        let now = now + layout.size();
        USED.set((now, peak.max(now)));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let (now, peak) = USED.get();
        USED.set((now.saturating_sub(layout.size()), peak));
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Peak = Peak;

/// The most memory `f` uses at once, on top of what was there before.
fn peak(f: impl FnOnce()) -> usize {
    let (before, _) = USED.get();
    USED.set((before, before));
    f();
    USED.get().1 - before
}

#[test]
fn many_messages_at_one_place_read_a_long_text_once() {
    // 200000 messages that all start at the same place, where a text of 100000 letters is: all but the
    // last are empty (each ends where the next starts), and the last is the text.
    let n = 200_000u32;
    let at = 4 + n * 4;
    let text: Vec<u8> = b"a\0"
        .iter()
        .copied()
        .cycle()
        .take(0)
        .chain(vec![b'a'; 100_000])
        .collect();
    let data = file(
        false,
        0,
        3,
        &[(b"TXT2", txt2_raw(false, &vec![at; n as usize], &text))],
    );
    let messages = data
        .as_slice()
        .as_msbt()
        .unwrap()
        .messages()
        .unwrap()
        .unwrap();
    let used = peak(|| {
        let mut total = 0;
        for i in 0..messages.len() {
            total += messages.get(i).unwrap().len();
        }
        assert_eq!(total, 100_000);
    });
    assert!(used < 1024, "{used} bytes for a file of {}", data.len());
}

#[test]
fn many_slots_over_one_group_of_labels_are_refused_quickly() {
    // 100000 slots that all point at one group which claims 4 billion labels.
    let n = 100_000usize;
    let at = 4 + n as u32 * 8;
    let label = [b"\x03abc".to_vec(), 1u32.to_le_bytes().to_vec()].concat();
    let data = file(
        false,
        1,
        3,
        &[(b"LBL1", lbl1(false, &vec![(u32::MAX, at); n], &label))],
    );
    let labels = data
        .as_slice()
        .as_msbt()
        .unwrap()
        .labels()
        .unwrap()
        .unwrap();
    let used = peak(|| {
        let all: Vec<_> = labels.iter().collect();
        // One label, and then the error: the second slot starts where the first group did.
        assert_eq!(all.len(), 2, "{}", all.len());
        assert!(all[1].is_err());
    });
    assert!(used < 1024, "{used}");
    let used = peak(|| {
        let _ = labels.find(b"abc");
        let _ = labels.find(b"other");
    });
    assert!(used < 1024, "{used}");
}

#[test]
fn a_source_that_is_not_a_slice_allocates_one_text_at_a_time() {
    let n = 1000u32;
    let at = 4 + n * 4;
    let data = file(
        false,
        0,
        3,
        &[(
            b"TXT2",
            txt2_raw(false, &vec![at; n as usize], &vec![b'a'; 50_000]),
        )],
    );
    let view = cartnip_core::View::new(data.as_slice());
    let messages = view.as_msbt().unwrap().messages().unwrap().unwrap();
    let used = peak(|| {
        for i in 0..messages.len() {
            let _ = messages.get(i).unwrap();
        }
    });
    // The last message is read whole, once.
    assert!(used < 2 * 50_000 + 1024, "{used}");
}
