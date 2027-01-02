//! Damaged and cut files give errors, never panics, and never use memory out of proportion to
//! the file. Single bytes, and pairs of 32-bit fields set to extreme values together, which is how
//! an overflow between two fields is found.
#![allow(unsafe_code)]

use cartnip_bch::{BchExt, Kind};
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
    include_bytes!("../../../../testdata/bch_rgba8_16x8.bch"),
    include_bytes!("../../../../testdata/bch_etc1a4_16x8.bch"),
    include_bytes!("../../../../testdata/bch_l4_16x8.bch"),
    include_bytes!("../../../../testdata/bch_mips.bch"),
    include_bytes!("../../../../testdata/bch_many.bch"),
];

/// Reads everything there is to read. Errors are fine.
fn read_all(file: &[u8]) {
    let Ok(cgfx) = file.as_bch() else { return };
    for kind in Kind::ALL {
        let Ok(dictionary) = cgfx.dictionary(kind) else {
            continue;
        };
        let _ = dictionary.names();
        let _ = dictionary.find("l8_16x8");
        for entry in dictionary.entries().flatten() {
            let _ = entry.name();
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
            assert!(file[..end].as_bch().is_err(), "cut at {end}");
        }
        for start in 1..file.len() {
            assert!(file[start..].as_bch().is_err(), "start at {start}");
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
    const EXTREMES: [u32; 4] = [0, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF];
    for file in [FILES[0], FILES[3]] {
        let mut data = file.to_vec();
        // Everything but the raw data, which is all alike.
        let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        let raw = word(0x14)..word(0x14) + word(0x2C);
        let structure: Vec<usize> = (0..data.len() / 4)
            .filter(|i| !raw.contains(&(i * 4)))
            .collect();
        for (n, &i) in structure.iter().enumerate() {
            for &j in &structure[n + 1..] {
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
    // The size is in the commands of the texture, as height and width in 11 bits each.
    let at = file
        .chunks_exact(4)
        .position(|w| w == [8, 0, 16, 0])
        .unwrap()
        * 4;
    let mut data = file.to_vec();
    for (w, h) in [(0x7FFu32, 0x7FFu32), (0x7FF, 8), (8, 0x7FF), (0x400, 0x400)] {
        data[at..at + 4].copy_from_slice(&(w << 16 | h).to_le_bytes());
        let used = peak(|| {
            let bch = data.as_bch().unwrap();
            let texture = bch.textures().unwrap().next().unwrap().unwrap();
            assert!(texture.to_rgba8(0).is_err());
        });
        assert!(used < 64 << 10, "{used}");
    }
}
