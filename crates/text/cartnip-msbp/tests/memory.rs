//! Small files that describe a lot must not cost a lot. Not tried on real files.
#![allow(unsafe_code)]

mod common;

use cartnip_msbp::MsbpExt;
use common::{file, half, offsets16, offsets32, word};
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
fn many_files_named_by_one_long_string_cost_nothing() {
    // 10000 names that all start at the same place, where a name of 1000 letters is.
    let n = 10_000u32;
    let at = 4 + n * 4;
    let mut text = vec![b'a'; 1000];
    text.push(0);
    for big in [false, true] {
        let data = file(
            big,
            0,
            3,
            &[(b"CTI1", offsets32(big, &vec![at; n as usize], &text))],
        );
        let files = data
            .as_slice()
            .as_msbp()
            .unwrap()
            .source_files()
            .unwrap()
            .unwrap();
        let used = peak(|| {
            let mut total = 0;
            for i in 0..files.len() {
                total += files.get(i).unwrap().len();
            }
            assert_eq!(total, 10_000_000);
        });
        assert!(used < 1024, "{used} bytes for a file of {}", data.len());
    }
}

#[test]
fn many_tags_with_one_long_record_cost_nothing() {
    // 4000 tags at one record: 500 parameter indices and a name of 1000 letters.
    let n = 4000u32;
    let at = 4 + n * 4;
    let mut record = half(false, 500).to_vec();
    for i in 0..500u16 {
        record.extend(half(false, i));
    }
    record.extend(vec![b'n'; 1000]);
    record.push(0);
    let data = file(
        false,
        0,
        3,
        &[(b"TAG2", offsets16(false, &vec![at; n as usize], &record))],
    );
    let tags = data.as_slice().as_msbp().unwrap().tags().unwrap().unwrap();
    let used = peak(|| {
        let mut total = 0;
        for i in 0..tags.len() {
            let tag = tags.get(i).unwrap();
            for p in 0..tag.parameters.len() {
                total += usize::from(tag.parameters.get(p).unwrap() & 1);
            }
            total += tag.name.len();
        }
        assert_eq!(total, 4000 * (250 + 1000));
    });
    assert!(used < 1024, "{used} bytes for a file of {}", data.len());
}

#[test]
fn many_enums_at_one_list_cost_nothing() {
    // 4000 enums that are one list of 50 values, which are one string.
    let n = 4000u32;
    let list = 4 + n * 4;
    let mut body = word(false, n).to_vec();
    body.extend(vec![list; n as usize].iter().flat_map(|o| word(false, *o)));
    body.extend(word(false, 50));
    let string = 4 + 50 * 4;
    for _ in 0..50 {
        body.extend(word(false, string));
    }
    body.extend(vec![b'v'; 300]);
    body.push(0);
    let data = file(false, 0, 3, &[(b"ALI2", body)]);
    let msbp = data.as_slice().as_msbp().unwrap();
    let used = peak(|| {
        let mut total = 0;
        for e in 0..n {
            let values = msbp.attribute_enum(e as u16).unwrap();
            for v in 0..values.len() {
                total += values.get(v).unwrap().len();
            }
        }
        assert_eq!(total, 4000 * 50 * 300);
    });
    assert!(used < 1024, "{used} bytes for a file of {}", data.len());
}
