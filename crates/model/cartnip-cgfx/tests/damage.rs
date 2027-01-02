//! Damaged and cut files give errors, never panics, and never use memory out of proportion to
//! the file. Single bytes, and pairs of 32-bit fields set to extreme values together, which is how
//! an overflow between two fields is found.
#![allow(unsafe_code)]

use cartnip_cgfx::{CgfxExt, Kind};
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

const FILES: [&[u8]; 5] = [
    include_bytes!("../../../../testdata/cgfx_rgba8_16x8.cgfx"),
    include_bytes!("../../../../testdata/cgfx_etc1a4_16x8.cgfx"),
    include_bytes!("../../../../testdata/cgfx_l4_16x8.cgfx"),
    include_bytes!("../../../../testdata/cgfx_mips.cgfx"),
    include_bytes!("../../../../testdata/cgfx_many.cgfx"),
];

/// Reads everything there is to read. Errors are fine.
fn read_all(file: &[u8]) {
    let Ok(cgfx) = file.as_cgfx() else { return };
    for kind in Kind::ALL {
        let Ok(dictionary) = cgfx.dictionary(kind) else {
            continue;
        };
        let _ = dictionary.names();
        let _ = dictionary.object_names();
        let _ = dictionary.find("l8_16x8");
        for entry in dictionary.entries().flatten() {
            let _ = entry.object_type();
            let _ = entry.object();
        }
    }
    let Ok(textures) = cgfx.textures() else {
        return;
    };
    for texture in textures.flatten() {
        let _ = texture.name();
        for face in 0..texture.faces() {
            let _ = texture.data(face);
            if let Ok(rgba) = texture.to_rgba8(face) {
                let size = texture.width() as usize * texture.height() as usize * 4;
                assert_eq!(rgba.len(), size);
                // 4 bits a pixel make 32 bits.
                assert!(rgba.len() <= 8 * file.len());
            }
        }
    }
}

fn checked(file: &[u8]) {
    let used = peak(|| read_all(file));
    assert!(
        used <= 16 * file.len() + (64 << 10),
        "{used} bytes for {} bytes",
        file.len()
    );
}

#[test]
fn every_length_cut_is_an_error() {
    for file in FILES {
        for end in 0..file.len() {
            assert!(file[..end].as_cgfx().is_err(), "cut at {end}");
        }
        for start in 1..file.len() {
            assert!(file[start..].as_cgfx().is_err(), "start at {start}");
        }
    }
}

#[test]
fn every_damaged_byte_is_handled() {
    for file in FILES {
        let mut data = file.to_vec();
        // Texture pixels are all alike: only the structure needs every byte.
        for at in 0..data.len() {
            for value in [
                0,
                0xFF,
                data[at] ^ 0x80,
                data[at] ^ 1,
                data[at] ^ 0x0F,
                data[at] ^ 0xF0,
            ] {
                let original = std::mem::replace(&mut data[at], value);
                checked(&data);
                data[at] = original;
            }
        }
    }
}

#[test]
fn pairs_of_fields_at_their_extremes() {
    const EXTREMES: [u32; 5] = [0, 1, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF];
    for file in &FILES[..4] {
        let mut data = file.to_vec();
        let words = data.len() / 4;
        // The pixels are the end of the file; the structure is before them.
        let structure = words.min(0x200 / 4 * 3);
        for i in 0..structure {
            for j in i + 1..structure {
                for a in EXTREMES {
                    for b in EXTREMES {
                        let (x, y) = (
                            file[i * 4..i * 4 + 4].to_vec(),
                            file[j * 4..j * 4 + 4].to_vec(),
                        );
                        data[i * 4..i * 4 + 4].copy_from_slice(&a.to_le_bytes());
                        data[j * 4..j * 4 + 4].copy_from_slice(&b.to_le_bytes());
                        checked(&data);
                        data[i * 4..i * 4 + 4].copy_from_slice(&x);
                        data[j * 4..j * 4 + 4].copy_from_slice(&y);
                    }
                }
            }
        }
    }
}

#[test]
fn a_huge_texture_costs_nothing() {
    let file = FILES[0];
    let object = file.windows(4).position(|w| w == b"TXOB").unwrap() - 4;
    let mut data = file.to_vec();
    // The image repeats the size, and must agree.
    let pointer = object + 0x38;
    let image =
        pointer + u32::from_le_bytes(file[pointer..pointer + 4].try_into().unwrap()) as usize;
    for (w, h) in [
        (0xFFFF_FFFFu32, 0xFFFF_FFFFu32),
        (0x1_0000, 0x1_0000),
        (0xFFFF_FFF8, 8),
        (8, 0xFFFF_FFF8),
    ] {
        data[object + 0x18..object + 0x1C].copy_from_slice(&h.to_le_bytes());
        data[object + 0x1C..object + 0x20].copy_from_slice(&w.to_le_bytes());
        data[image..image + 4].copy_from_slice(&h.to_le_bytes());
        data[image + 4..image + 8].copy_from_slice(&w.to_le_bytes());
        let used = peak(|| {
            let cgfx = data.as_cgfx().unwrap();
            let texture = cgfx.textures().unwrap().next().unwrap().unwrap();
            assert!(texture.data(0).is_ok());
            assert!(texture.to_rgba8(0).is_err());
        });
        assert!(used < 64 << 10, "{used}");
    }
}

#[test]
fn many_entries_with_one_long_name_cost_little() {
    // Every name pointer of the textures leads to the same 1000 bytes at the end of the file.
    let mut data = FILES[4].to_vec();
    let dict = data.windows(4).position(|w| w == b"DICT").unwrap();
    let count = u32::from_le_bytes(data[dict + 8..dict + 12].try_into().unwrap()) as usize;
    let name = data.len();
    data.extend([b'A'; 1000]);
    data.push(0);
    let size = (data.len() as u32).to_le_bytes();
    data[0xC..0x10].copy_from_slice(&size);
    for i in 1..=count {
        let at = dict + 12 + i * 16 + 8;
        data[at..at + 4].copy_from_slice(&((name - at) as u32).to_le_bytes());
    }
    let used = peak(|| {
        let cgfx = data.as_cgfx().unwrap();
        assert!(cgfx.dictionary(Kind::Textures).unwrap().names().is_err());
    });
    assert!(used <= 16 * data.len(), "{used}");
    // One long name is fine.
    let one = data
        .as_cgfx()
        .unwrap()
        .dictionary(Kind::Textures)
        .unwrap()
        .entry(0)
        .unwrap();
    assert_eq!(one.name().unwrap().len(), 1000);
}
