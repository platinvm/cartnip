//! `sprite4.ncgr` (12 tiles of 4 bits, 4 per row) and `sprite8.ncgr` (12 of 8 bits, 3 per row)
//! have their headers written by our own fixture script, because no tool reads NCGR files: ndspy
//! 4.2.0 has no reader. What ndspy decides is the pixels: `loadImageTiles` gives the indices
//! and `renderImageTiles` the coloured image, both in `testdata` and compared here. So the
//! meaning of the header fields (depth code, size in tiles, linear flag, mapping) is *not*
//! checked against anything independent, nor are linear pixels, for which ndspy has no mode.
//! Not tried on real files.

use cartnip_bgr555::Palette;
use cartnip_ncgr::NcgrExt;
use cartnip_tiles::{Depth, Tiles};

struct Case {
    file: &'static [u8],
    depth: Depth,
    columns: usize,
    indices: &'static [u8],
    rgba: &'static [u8],
}

const CASES: [Case; 2] = [
    Case {
        file: include_bytes!("../../../../testdata/sprite4.ncgr"),
        depth: Depth::Bpp4,
        columns: 4,
        indices: include_bytes!("../../../../testdata/tiles4.indices"),
        rgba: include_bytes!("../../../../testdata/tiles4.rgba"),
    },
    Case {
        file: include_bytes!("../../../../testdata/sprite8.ncgr"),
        depth: Depth::Bpp8,
        columns: 3,
        indices: include_bytes!("../../../../testdata/tiles8.indices"),
        rgba: include_bytes!("../../../../testdata/tiles8.rgba"),
    },
];
const PALETTE: &[u8] = include_bytes!("../../../../testdata/palette256.pal");

#[test]
fn tiles_and_image_like_ndspy() {
    let palette = Palette::new(PALETTE);
    for c in &CASES {
        let ncgr = c.file.as_ncgr().unwrap();
        assert_eq!(ncgr.depth(), c.depth);
        assert_eq!(
            ncgr.size_in_tiles(),
            Some((c.columns as u16, 12 / c.columns as u16))
        );
        assert!(!ncgr.is_linear());
        assert_eq!(ncgr.tile_step(), None);
        let tiles = ncgr.tiles();
        assert_eq!(tiles.len(), 12);
        for (i, want) in c.indices.chunks(64).enumerate() {
            assert_eq!(tiles.get(i).unwrap()[..], *want, "{:?} tile {i}", c.depth);
        }
        // The file's own width wins over the one passed in.
        let image = ncgr.to_image(1).unwrap();
        assert_eq!(image, ncgr.to_image(99).unwrap());
        assert_eq!(
            (image.width, image.height),
            (c.columns * 8, 12 / c.columns * 8)
        );
        let rgba = image.to_rgba8(&palette).unwrap();
        assert_eq!(rgba.len(), c.rgba.len());
        for (i, (got, want)) in rgba.chunks(4).zip(c.rgba.chunks(4)).enumerate() {
            assert_eq!(got[3], want[3], "{:?} pixel {i}", c.depth);
            if want[3] != 0 {
                assert_eq!(got, want, "{:?} pixel {i}", c.depth);
            }
        }
    }
}

#[test]
fn linear_pixels_run_along_rows() {
    // Not compared with ndspy. In a linear file the first row of pixels is the first bytes, low
    // nibble first for 4 bits.
    let raw = include_bytes!("../../../../testdata/tiles4.bin");
    let mut file = CASES[0].file.to_vec();
    file[0x18 + 0xC] = 1;
    let ncgr = file.as_ncgr().unwrap();
    assert!(ncgr.is_linear());
    let image = ncgr.to_image(1).unwrap();
    assert_eq!((image.width, image.height), (32, 24));
    for x in 0..32 {
        let byte = raw[x / 2];
        assert_eq!(
            image.pixels[x],
            if x % 2 == 0 { byte & 15 } else { byte >> 4 }
        );
    }
    assert_eq!(image.pixels[32], raw[16] & 15);
}

#[test]
fn huge_column_counts_do_not_overflow() {
    let mut file = CASES[0].file.to_vec();
    file[0x18 + 0xC] = 1;
    file[0x18..0x1C].fill(0xFF); // no size of its own
    let ncgr = file.as_ncgr().unwrap();
    assert!(ncgr.is_linear() && ncgr.size_in_tiles().is_none());
    for columns in [usize::MAX, usize::MAX / 8 + 2] {
        // Not even one row is that wide.
        assert_eq!(ncgr.to_image(columns).unwrap().height, 0);
    }
    assert!(ncgr.to_image(0).is_err());
}

#[test]
fn the_mapping_sets_the_tile_step() {
    let mut file = CASES[0].file.to_vec();
    for (mapping, step) in [
        (0x10u32, Some(32)),
        (0x10 | 1 << 20, Some(64)),
        (0x10 | 3 << 20, Some(256)),
        (3 << 20, None),
    ] {
        file[0x18 + 8..0x18 + 12].copy_from_slice(&mapping.to_le_bytes());
        assert_eq!(file.as_ncgr().unwrap().tile_step(), step);
    }
}

/// Real files have a section size, and a file size, that leave out the last bytes of the pixels.
#[test]
fn pixels_that_go_past_their_section_are_read_whole() {
    let file = CASES[0].file;
    let mut short = file.to_vec();
    // The section and the file are 8 bytes too short, and the file goes on.
    let (section, whole) = (
        u32::from_le_bytes(file[0x14..0x18].try_into().unwrap()),
        file.len(),
    );
    short[0x14..0x18].copy_from_slice(&(section - 8).to_le_bytes());
    short[8..12].copy_from_slice(&((whole - 8) as u32).to_le_bytes());
    let ncgr = short.as_ncgr().unwrap();
    assert_eq!(ncgr.data().len(), 0x180);
    assert_eq!(ncgr.tiles().len(), 12);
    assert_eq!(
        ncgr.to_image(0).unwrap(),
        file.as_ncgr().unwrap().to_image(0).unwrap()
    );
    // When the file really ends there, the data does too.
    let ncgr = short[..whole - 8].as_ncgr().unwrap();
    assert_eq!(ncgr.data().len(), 0x180 - 8);
    assert_eq!(ncgr.tiles().len(), 11);
}

#[test]
fn pixels_do_not_reach_into_a_following_section() {
    let file = CASES[0].file;
    let mut short = file.to_vec();
    let section = u32::from_le_bytes(file[0x14..0x18].try_into().unwrap());
    short[0x14..0x18].copy_from_slice(&(section - 8).to_le_bytes());
    // A section of 8 bytes follows, which is what the missing pixels would be taken from.
    let mut with = short[..file.len() - 8].to_vec();
    with.extend(b"SOPC\x08\0\0\0");
    with.extend(&file[file.len() - 8..]);
    let len = with.len() as u32;
    with[8..12].copy_from_slice(&len.to_le_bytes());
    with[14] = 2;
    let ncgr = with.as_ncgr().unwrap();
    assert_eq!(ncgr.data().len(), 0x180 - 8);
}

#[test]
fn other_files_are_rejected() {
    assert!(include_bytes!("../../../../testdata/sprite4.nclr")
        .as_ncgr()
        .is_err());
    assert!(CASES[0].file[..0x20].as_ncgr().is_err());
    let mut file = CASES[0].file.to_vec();
    file[0x18 + 4] = 7; // not a depth
    assert!(file.as_ncgr().is_err());
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    if let Ok(ncgr) = data.as_ncgr() {
        let _ = (ncgr.size_in_tiles(), ncgr.tile_step());
        assert!(ncgr.data().len() <= data.len());
        let _ = ncgr.tiles().decode_all().map(|t| t.for_each(drop));
        for columns in [0, 1, 5, usize::MAX] {
            if let Ok(image) = ncgr.to_image(columns) {
                assert_eq!(image.pixels.len(), image.width * image.height);
                // Two pixels per byte at most, and one row of padding.
                assert!(image.pixels.len() <= data.len() * 2 + 64 * 64);
            }
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for c in &CASES {
        for i in 0..c.file.len() {
            for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, c.file[i] ^ 0x55] {
                let mut damaged = c.file.to_vec();
                damaged[i] = value;
                use_it(&damaged);
            }
            // A linear file shares the data but not the image code.
            let mut linear = c.file.to_vec();
            linear[0x18 + 0xC] = 1;
            linear[i] ^= 0xFF;
            use_it(&linear);
        }
        for len in 0..=c.file.len() {
            use_it(&c.file[..len]);
        }
    }
}

/// 3,341 real NCGRs of Pokemon Black store a section size (and file size) larger than the file,
/// with all the declared pixels there. A cut file is not that: the pixels are missing.
#[test]
fn a_section_size_larger_than_the_file_is_forgiven_only_if_the_pixels_are_there() {
    for c in &CASES {
        let mut file = c.file.to_vec();
        file[8..12].copy_from_slice(&0x2030u32.to_le_bytes());
        file[0x14..0x18].copy_from_slice(&0x2020u32.to_le_bytes());
        let ncgr = file.as_ncgr().unwrap();
        assert_eq!(ncgr.data(), c.file.as_ncgr().unwrap().data());
        assert_eq!(
            ncgr.to_image(c.columns).unwrap(),
            c.file.as_ncgr().unwrap().to_image(c.columns).unwrap()
        );
        // One pixel byte less than declared.
        assert!(file[..file.len() - 1].as_ncgr().is_err());
    }
}

#[test]
fn a_linear_picture_cut_into_tiles_is_the_same_picture() {
    for (file, columns) in [
        (
            &include_bytes!("../../../../testdata/sprite4.ncgr")[..],
            4u16,
        ),
        (&include_bytes!("../../../../testdata/sprite8.ncgr")[..], 2),
    ] {
        let tiled = file.as_ncgr().unwrap();
        assert_eq!(tiled.tile_data().unwrap(), tiled.data().to_vec());
        let mut linear = file.to_vec();
        linear[0x18 + 0xC] = 1;
        linear[0x1A..0x1C].copy_from_slice(&columns.to_le_bytes());
        let linear = linear.as_ncgr().unwrap();
        let data = linear.tile_data().unwrap();
        let image = linear.to_image(0).unwrap();
        assert_eq!(data.len(), linear.data().len());
        assert_eq!(
            Tiles::new(&data[..], linear.depth())
                .to_image(columns.into())
                .unwrap(),
            image
        );
    }
}
