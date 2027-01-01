//! A small file whose commands draw without end must be refused before it uses much memory.
#![allow(unsafe_code)]

use cartnip_nsbmd::NsbmdExt;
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

fn word(data: &[u8], at: usize) -> usize {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize
}

fn set_word(data: &mut [u8], at: usize, value: usize) {
    data[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
}

/// What the first entry of the dictionary at `at` leads to, relative to its section.
fn first_entry(data: &[u8], at: usize) -> usize {
    let entries = at + usize::from(data[at + 6]) + usize::from(data[at + 7]) * 256;
    word(data, entries + 4)
}

#[test]
fn models_with_too_many_vertices() {
    let mut file = include_bytes!("../../../../testdata/model.nsbmd").to_vec();
    // Replace the first shape's commands with one endless triangle strip at the end of the file.
    let models = word(&file, 16);
    let model = models + first_entry(&file, models + 8);
    let shapes = model + word(&file, model + 0xC);
    let shape = shapes + first_entry(&file, shapes);
    file.resize(file.len().next_multiple_of(4), 0);
    let commands = file.len();
    file.extend([0x40, 0, 0, 0, 2, 0, 0, 0]);
    file.extend(
        [[0x24; 4], [1; 4], [1; 4], [1; 4], [1; 4]]
            .concat()
            .repeat(400_000),
    );
    let end = file.len();
    set_word(&mut file, shape + 8, commands - shape);
    set_word(&mut file, shape + 12, end - commands);
    set_word(&mut file, model, end - model);
    set_word(&mut file, models + 4, end - models);

    let nsbmd = file.as_nsbmd().unwrap();
    let model = nsbmd.models().unwrap().next().unwrap().unwrap();
    let used = peak(|| {
        let error = model.mesh().unwrap_err();
        assert!(error.to_string().contains("too many vertices"), "{error}");
    });
    assert!(used < 200 << 20, "used {used} bytes");
}
