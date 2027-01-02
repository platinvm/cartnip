//! Small files that describe a lot must not cost a lot. Not tried on real files.
#![allow(unsafe_code)]

use cartnip_byaml::{ByamlExt, Value};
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

/// A little-endian file: a table with one text of `len` letters, and an array of `count` nodes of the
/// given type, all with the word 0 (the text, or the first thing in the file).
fn file(len: usize, count: u32, kind: u8) -> Vec<u8> {
    let mut table = vec![0xC2, 1, 0, 0];
    table.extend(12u32.to_le_bytes());
    table.extend((12 + len as u32 + 1).to_le_bytes());
    table.extend(vec![b'x'; len]);
    table.push(0);
    table.resize(table.len().next_multiple_of(4), 0);
    let mut out = b"YB\x02\x00".to_vec();
    out.extend(0u32.to_le_bytes());
    out.extend(16u32.to_le_bytes());
    out.extend((16 + table.len() as u32).to_le_bytes());
    out.extend(table);
    out.extend([0xC0, count as u8, (count >> 8) as u8, (count >> 16) as u8]);
    out.extend(vec![kind; count as usize]);
    out.resize(out.len().next_multiple_of(4), 0);
    out.extend(vec![0; count as usize * 4]);
    out
}

#[test]
fn a_walk_over_nodes_that_share_one_long_text_is_small() {
    let data = file(4000, 100_000, 0xA0);
    assert!(data.len() > 500_000);
    let used = peak(|| {
        let mut count = 0;
        for node in data.as_slice().as_byaml().unwrap().walk().unwrap() {
            let Value::String(text) = node.unwrap().value else {
                continue;
            };
            assert_eq!(text.len(), 4000);
            count += 1;
        }
        assert_eq!(count, 100_000);
    });
    // The walk keeps a stack of containers and nothing of the texts.
    assert!(used < 4096, "{used} bytes for a file of {}", data.len());
}

#[test]
fn a_file_over_a_file_source_reads_texts_one_at_a_time() {
    // Reading a text of an owned, non-slice source allocates that text and frees it again.
    let data = file(4000, 20_000, 0xA0);
    let view = cartnip_core::View::new(data.as_slice());
    let used = peak(|| {
        for node in view.as_byaml().unwrap().walk().unwrap() {
            node.unwrap();
        }
    });
    assert!(used < 16 * 1024, "{used}");
}

#[test]
fn nodes_of_every_size_in_one_array_cost_nothing_to_open() {
    // An array that says it has 16 million elements: nothing is allocated for them.
    let mut data = file(1, 1, 0xA0);
    let array_at = data.len() - 12;
    data[array_at + 1..array_at + 4].copy_from_slice(&[0xFF; 3]);
    let used = peak(|| {
        // It does not fit, so it is refused before anything else happens.
        assert!(data.as_slice().as_byaml().is_err());
    });
    assert!(used < 1024, "{used}");
}
