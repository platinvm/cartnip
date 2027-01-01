//! `sprite4.nclr` (two palettes of 16 colours) and `sprite8.nclr` (one of 256) have their headers
//! written by our own fixture script, because no tool reads NCLR files: ndspy 4.2.0 has no
//! reader. What ndspy decides is the colours (`unpack255`, in `sprite*.rgb`), which the test
//! compares. So the meaning of the header fields (depth, size, offset) is *not* checked against
//! anything independent. Not tried on real files.

use cartnip_nclr::NclrExt;
use cartnip_tiles::Depth;

const CASES: [(&[u8], &[u8], Depth, usize); 2] = [
    (
        include_bytes!("../../../../testdata/sprite4.nclr"),
        include_bytes!("../../../../testdata/sprite4.rgb"),
        Depth::Bpp4,
        32,
    ),
    (
        include_bytes!("../../../../testdata/sprite8.nclr"),
        include_bytes!("../../../../testdata/sprite8.rgb"),
        Depth::Bpp8,
        256,
    ),
];

fn rgb<B: cartnip_core::Bytes>(palette: &cartnip_bgr555::Palette<B>) -> Vec<u8> {
    palette
        .colors()
        .unwrap()
        .flat_map(|c| c.to_rgb8())
        .collect()
}

#[test]
fn colors_like_ndspy() {
    for (file, want, depth, count) in CASES {
        let nclr = file.as_nclr().unwrap();
        assert_eq!(nclr.depth(), depth);
        assert_eq!(nclr.colors().len(), count);
        assert_eq!(rgb(&nclr.colors()), want);
    }
}

#[test]
fn palettes_are_cut_by_depth() {
    let (file, want, ..) = CASES[0];
    let nclr = file.as_nclr().unwrap();
    for n in 0..2 {
        assert_eq!(
            rgb(&nclr.palette(n).unwrap().unwrap()),
            want[n * 48..][..48]
        );
    }
    for n in [2, 3, usize::MAX / 32, usize::MAX] {
        assert!(nclr.palette(n).unwrap().is_none(), "{n}");
    }
    let (file, want, ..) = CASES[1];
    let nclr = file.as_nclr().unwrap();
    assert_eq!(rgb(&nclr.palette(0).unwrap().unwrap()), want);
    assert!(nclr.palette(1).unwrap().is_none());
}

#[test]
fn a_wrong_size_falls_back_to_the_section() {
    for size in [0, 0xFFFF_FFFF, 4] {
        let mut file = CASES[0].0.to_vec();
        file[0x20..0x24].copy_from_slice(&u32::to_le_bytes(size));
        let n = file.as_nclr().unwrap().colors().len();
        assert_eq!(n, if size == 4 { 2 } else { 32 }, "size {size}");
    }
}

#[test]
fn listed_palettes_are_found_by_number() {
    // Only the second palette is stored, and it is number 3.
    let mut file = CASES[0].0[..0x18 + 16 + 32].to_vec();
    file[0x14..0x18].copy_from_slice(&u32::to_le_bytes(8 + 16 + 32)); // the section now ends here
                                                                      // The stored colours are those of the first palette here, which is enough to see the lookup.
    file.extend(b"PMCP\x12\0\0\0\x01\0\xEF\xBE\x08\0\0\0\x03\0");
    let size = file.len() as u32;
    file[8..12].copy_from_slice(&size.to_le_bytes());
    file[14] = 2;
    let nclr = file.as_nclr().unwrap();
    assert_eq!(rgb(&nclr.palette(3).unwrap().unwrap()), CASES[0].1[..48]);
    for n in [0, 1, 2, 4, usize::MAX] {
        assert!(nclr.palette(n).unwrap().is_none(), "{n}");
    }
}

#[test]
fn other_files_are_rejected() {
    assert!(b"RGCN\xFF\xFE\0\x01".as_nclr().is_err());
    assert!(CASES[0].0[..0x14].as_nclr().is_err());
    let mut file = CASES[0].0.to_vec();
    file[0x18] = 5; // not a depth
    assert!(file.as_nclr().is_err());
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    if let Ok(nclr) = data.as_nclr() {
        assert!(nclr.colors().len() <= data.len() / 2);
        let _ = nclr.colors().colors().map(|c| c.for_each(drop));
        for n in [0, 1, 2, 3, 15, 255, usize::MAX] {
            if let Ok(Some(palette)) = nclr.palette(n) {
                assert!(palette.len() <= 256);
            }
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for (file, ..) in CASES {
        // The 256-colour file is sampled: the header, and then every 7th byte.
        for i in (0..file.len()).filter(|i| *i < 0x40 || i % 7 == 0) {
            for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, file[i] ^ 0x55] {
                let mut damaged = file.to_vec();
                damaged[i] = value;
                use_it(&damaged);
            }
        }
        for len in 0..=file.len() {
            use_it(&file[..len]);
        }
    }
}
