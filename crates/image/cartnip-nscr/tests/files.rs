//! `sprite.nscr` holds the 128 map entries of `map.bin` (every flip and many palettes and tile
//! numbers), with a header written by our own fixture script, because no tool reads NSCR files:
//! ndspy 4.2.0 has no reader. What ndspy decides is the entries: `TilemapTile` gives tile number,
//! flips and palette of each (`map.fields`), compared here. So the meaning of the header fields
//! (size in pixels, the format that makes entries one byte) is *not* checked against anything
//! independent. Not tried on real files.

use cartnip_nscr::NscrExt;

const FILE: &[u8] = include_bytes!("../../../../testdata/sprite.nscr");
const MAP: &[u8] = include_bytes!("../../../../testdata/map.bin");
const FIELDS: &[u8] = include_bytes!("../../../../testdata/map.fields");

#[test]
fn entries_like_ndspy() {
    let nscr = FILE.as_nscr().unwrap();
    assert_eq!((nscr.width(), nscr.height()), (256, 256));
    assert!(!nscr.is_affine());
    assert_eq!(nscr.len(), 128);
    assert_eq!(FIELDS.len(), 128 * 5);
    for i in 0..128 {
        let e = nscr.get(i).unwrap();
        let f = &FIELDS[i * 5..][..5];
        assert_eq!(e.tile(), u16::from_le_bytes([f[0], f[1]]), "entry {i}");
        assert_eq!(
            (e.flip_x(), e.flip_y()),
            (f[2] != 0, f[3] != 0),
            "entry {i}"
        );
        assert_eq!(e.palette(), f[4], "entry {i}");
    }
    assert!(nscr.get(128).is_err());
    assert!(nscr.get(usize::MAX).is_err());
}

#[test]
fn affine_entries_are_bytes() {
    // Not compared with ndspy: its 8-bit formats are not the affine screens of NSCR files.
    let mut file = FILE.to_vec();
    file[0x18 + 6] = 1;
    let nscr = file.as_nscr().unwrap();
    assert!(nscr.is_affine());
    assert_eq!(nscr.len(), 256);
    for (i, byte) in MAP.iter().enumerate() {
        assert_eq!(nscr.get(i).unwrap().0, u16::from(*byte), "entry {i}");
    }
    assert!(nscr.get(256).is_err());
}

#[test]
fn a_wrong_size_falls_back_to_the_section() {
    for size in [0u32, 0xFFFF_FFFF, 6] {
        let mut file = FILE.to_vec();
        file[0x18 + 8..0x18 + 12].copy_from_slice(&size.to_le_bytes());
        let n = file.as_nscr().unwrap().len();
        assert_eq!(n, if size == 6 { 3 } else { 128 }, "size {size}");
    }
}

#[test]
fn other_files_are_rejected() {
    assert!(include_bytes!("../../../../testdata/sprite4.nclr")
        .as_nscr()
        .is_err());
    assert!(FILE[..0x20].as_nscr().is_err());
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    if let Ok(nscr) = data.as_nscr() {
        assert!(nscr.len() <= data.len());
        let _ = nscr.is_empty();
        for i in (0..nscr.len()).chain([usize::MAX / 2, usize::MAX]) {
            if let Ok(e) = nscr.get(i) {
                let _ = (e.tile(), e.flip_x(), e.flip_y(), e.palette());
            } else {
                assert!(i >= nscr.len());
            }
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for i in 0..FILE.len() {
        for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, FILE[i] ^ 0x55] {
            let mut damaged = FILE.to_vec();
            damaged[i] = value;
            use_it(&damaged);
        }
    }
    for len in 0..=FILE.len() {
        use_it(&FILE[..len]);
    }
}

#[test]
fn a_section_size_larger_than_the_file_is_forgiven_only_if_the_entries_are_there() {
    let mut file = FILE.to_vec();
    file[8..12].copy_from_slice(&0x2030u32.to_le_bytes());
    file[0x14..0x18].copy_from_slice(&0x2020u32.to_le_bytes());
    assert_eq!(file.as_nscr().unwrap().len(), 128);
    assert!(file[..file.len() - 1].as_nscr().is_err());
}
