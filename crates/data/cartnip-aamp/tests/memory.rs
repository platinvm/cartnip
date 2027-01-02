//! Small files that describe a lot must not cost a lot. Not tried on real files.
#![allow(unsafe_code)]

mod common;

use cartnip_aamp::{AampExt, Node, Value};
use common::with_params;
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
fn a_walk_over_parameters_that_share_one_long_text_is_small() {
    // 20000 parameters that are all the same string of 4000 letters, and a buffer as long as the file.
    let mut text = vec![b'x'; 4000];
    text.push(0);
    let data = with_params(&vec![(20, 0, 0); 20_000], &[text]);
    assert!(data.len() > 150_000);
    let used = peak(|| {
        let mut count = 0;
        for item in data.as_slice().as_aamp().unwrap().walk() {
            let item = item.unwrap();
            if let Node::Parameter(p) = item.node {
                let Value::StringRef(s) = p.value().unwrap() else {
                    panic!("a string");
                };
                assert_eq!(s.len(), 4000);
                count += 1;
            }
        }
        assert_eq!(count, 20_000);
    });
    assert!(used < 4096, "{used} bytes for a file of {}", data.len());
}

#[test]
fn buffers_that_claim_to_be_huge_cost_nothing() {
    let data = with_params(&vec![(13, 0, 4); 1000], &[vec![0xFF; 8]]);
    let used = peak(|| {
        let object = data
            .as_slice()
            .as_aamp()
            .unwrap()
            .root()
            .object_at(0)
            .unwrap();
        for param in object.iter() {
            assert!(param.unwrap().value().is_err());
        }
    });
    assert!(used < 1024, "{used}");
}
