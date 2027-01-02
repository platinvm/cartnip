//! Every expected file was written by ndspy 4.2.0, see `tools/make_fixtures.py`: the pixel
//! indices (`ndspy.graphics2D.loadImageTiles`), the image laid out in rows of tiles and coloured
//! with a palette (`renderImageTiles`), and the fields and flipped pixels of map entries
//! (`TilemapTile`). Not tried on real files.

use cartnip_bgr555::Palette;
use cartnip_tiles::{unpack_linear, Depth, MapEntry, Tile, Tiles};

const PALETTE: &[u8] = include_bytes!("../../../../testdata/palette256.pal");

struct Case {
    depth: Depth,
    columns: usize,
    bin: &'static [u8],
    indices: &'static [u8],
    rgba: &'static [u8],
}

const CASES: [Case; 2] = [
    Case {
        depth: Depth::Bpp4,
        columns: 4,
        bin: include_bytes!("../../../../testdata/tiles4.bin"),
        indices: include_bytes!("../../../../testdata/tiles4.indices"),
        rgba: include_bytes!("../../../../testdata/tiles4.rgba"),
    },
    Case {
        depth: Depth::Bpp8,
        columns: 3,
        bin: include_bytes!("../../../../testdata/tiles8.bin"),
        indices: include_bytes!("../../../../testdata/tiles8.indices"),
        rgba: include_bytes!("../../../../testdata/tiles8.rgba"),
    },
];

#[test]
fn decodes_like_ndspy() {
    for c in &CASES {
        let tiles = Tiles::new(c.bin, c.depth);
        assert_eq!(tiles.len(), 12);
        let want: Vec<&[u8]> = c.indices.chunks(64).collect();
        for (i, tile) in tiles.decode_all().unwrap().enumerate() {
            assert_eq!(tile[..], *want[i], "{:?} tile {i}", c.depth);
            assert_eq!(tiles.get(i).unwrap()[..], *want[i]);
        }
        // Tiles in one row are the same as a run of pixels for 8bpp, and unpack_linear
        // does the same as the tile decoder when given one tile at a time.
        for (i, raw) in c.bin.chunks(c.depth.tile_size()).enumerate() {
            assert_eq!(unpack_linear(raw, c.depth)[..], *want[i]);
        }
    }
}

#[test]
fn image_and_palette_like_ndspy() {
    let palette = Palette::new(PALETTE);
    for c in &CASES {
        let image = Tiles::new(c.bin, c.depth).to_image(c.columns).unwrap();
        assert_eq!(
            (image.width, image.height),
            (c.columns * 8, 12 / c.columns * 8)
        );
        let rgba = image.to_rgba8(&palette).unwrap();
        // ndspy leaves the colour of transparent pixels at 0, we keep the palette's.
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
fn map_entries_like_ndspy() {
    let map = include_bytes!("../../../../testdata/map.bin");
    let fields = include_bytes!("../../../../testdata/map.fields");
    let flipped = include_bytes!("../../../../testdata/map.flipped");
    let ramp: Tile = core::array::from_fn(|i| i as u8);
    assert_eq!(map.len() / 2 * 5, fields.len());
    assert_eq!(map.len() / 2 * 64, flipped.len());
    for (i, raw) in map.chunks(2).enumerate() {
        let e = MapEntry(u16::from_le_bytes([raw[0], raw[1]]));
        let f = &fields[i * 5..][..5];
        assert_eq!(e.tile(), u16::from_le_bytes([f[0], f[1]]), "entry {i}");
        assert_eq!(
            (e.flip_x(), e.flip_y()),
            (f[2] != 0, f[3] != 0),
            "entry {i}"
        );
        assert_eq!(e.palette(), f[4], "entry {i}");
        assert_eq!(e.apply(&ramp)[..], flipped[i * 64..][..64], "entry {i}");
    }
}

/// Any bytes are tiles, so nothing can be damaged: cutting at every length gives only whole
/// tiles, and anything past the end is an error. Sizes are in proportion to the input.
#[test]
fn every_length_and_index_is_an_error_or_a_tile() {
    for c in &CASES {
        for cut in 0..=c.bin.len() {
            let tiles = Tiles::new(&c.bin[..cut], c.depth);
            let n = cut / c.depth.tile_size();
            assert_eq!(tiles.len(), n);
            assert_eq!(tiles.decode_all().unwrap().count(), n);
            for i in [n, n + 1, usize::MAX / 64, usize::MAX] {
                assert!(tiles.get(i).is_err(), "cut {cut}, index {i}");
            }
            for columns in [1, 5, usize::MAX] {
                let image = tiles.to_image(columns).unwrap();
                assert_eq!(image.pixels.len(), image.width * image.height);
                assert!(image.pixels.len() <= (n + 4) * 64);
            }
            assert!(tiles.to_image(0).is_err());
        }
    }
}

#[test]
fn depth_codes_of_ds_files() {
    assert_eq!(Depth::from_nitro(3), Ok(Depth::Bpp4));
    assert_eq!(Depth::from_nitro(4), Ok(Depth::Bpp8));
    for code in [0, 1, 2, 5, 0x1_0003, u32::MAX] {
        assert!(matches!(
            Depth::from_nitro(code),
            Err(cartnip_core::Error::Invalid(_))
        ));
    }
}
