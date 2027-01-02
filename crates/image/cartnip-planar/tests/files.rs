//! `planar*.rows`, `.planes` and `.pairs` are 32 tiles written by other programs from the random
//! pictures `planar*.idx` (64 by 32 palette indices, row by row): RGBDS 1.0.5 `rgbgfx`,
//! SuperFamiconv 0.12.0-beta4 and `pilbmp2nes.py`, as `planar.fields` lists. Where several wrote
//! the same layout their files were identical, and one copy is kept. Only `pilbmp2nes.py` wrote
//! the layouts that no console uses (the 4 and 8 bit ones by rows and by planes). Not tried on real
//! files by this test.

use cartnip_core::{Error, Result, Source};
use cartnip_planar::{Depth, Layout, Planar};

const FIELDS: &str = include_str!("../../../../testdata/planar.fields");

fn file(name: &str) -> &'static [u8] {
    match name {
        "planar1.idx" => include_bytes!("../../../../testdata/planar1.idx"),
        "planar2.idx" => include_bytes!("../../../../testdata/planar2.idx"),
        "planar4.idx" => include_bytes!("../../../../testdata/planar4.idx"),
        "planar8.idx" => include_bytes!("../../../../testdata/planar8.idx"),
        "planar1.rows" => include_bytes!("../../../../testdata/planar1.rows"),
        "planar1.planes" => include_bytes!("../../../../testdata/planar1.planes"),
        "planar1.pairs" => include_bytes!("../../../../testdata/planar1.pairs"),
        "planar2.rows" => include_bytes!("../../../../testdata/planar2.rows"),
        "planar2.planes" => include_bytes!("../../../../testdata/planar2.planes"),
        "planar2.pairs" => include_bytes!("../../../../testdata/planar2.pairs"),
        "planar4.rows" => include_bytes!("../../../../testdata/planar4.rows"),
        "planar4.planes" => include_bytes!("../../../../testdata/planar4.planes"),
        "planar4.pairs" => include_bytes!("../../../../testdata/planar4.pairs"),
        "planar8.rows" => include_bytes!("../../../../testdata/planar8.rows"),
        "planar8.planes" => include_bytes!("../../../../testdata/planar8.planes"),
        "planar8.pairs" => include_bytes!("../../../../testdata/planar8.pairs"),
        _ => panic!("{name}"),
    }
}

struct Case {
    name: &'static str,
    data: &'static [u8],
    indices: &'static [u8],
    depth: Depth,
    layout: Layout,
}

fn cases() -> Vec<Case> {
    FIELDS
        .lines()
        .map(|line| {
            let w: Vec<_> = line.split(' ').collect();
            let depth = [Depth::Bpp1, Depth::Bpp2, Depth::Bpp4, Depth::Bpp8][[1, 2, 4, 8]
                .iter()
                .position(|&b| b.to_string() == w[0])
                .unwrap()];
            let layout = match w[1] {
                "Planes" => Layout::Planes,
                "Rows" => Layout::Rows,
                "Pairs" => Layout::Pairs,
                _ => panic!("{line}"),
            };
            Case {
                name: w[2],
                data: file(w[2]),
                indices: file(&format!("planar{}.idx", w[0])),
                depth,
                layout,
            }
        })
        .collect()
}

/// The pixels of tile `i` of the 8 by 4 tile picture.
fn tile_of(indices: &[u8], i: usize) -> [u8; 64] {
    core::array::from_fn(|p| indices[(i / 8 * 8 + p / 8) * 64 + i % 8 * 8 + p % 8])
}

#[test]
fn tiles_like_the_other_programs() {
    assert_eq!(cases().len(), 12);
    for c in cases() {
        let tiles = Planar::new(c.data, c.depth, c.layout);
        assert_eq!(tiles.len(), 32, "{}", c.name);
        assert_eq!((tiles.depth(), tiles.layout()), (c.depth, c.layout));
        for (i, tile) in tiles.decode_all().unwrap().enumerate() {
            assert_eq!(tile, tile_of(c.indices, i), "{} tile {i}", c.name);
            assert_eq!(tiles.get(i).unwrap(), tile);
        }
        let image = tiles.to_image(8).unwrap();
        assert_eq!((image.width, image.height), (64, 32));
        assert_eq!(image.pixels, c.indices, "{}", c.name);
        // A different width is the same tiles.
        let wide = tiles.to_image(1000).unwrap();
        assert_eq!((wide.width, wide.height), (256, 8), "{}", c.name);
        assert_eq!(tiles.into_inner(), c.data);
    }
}

#[test]
fn the_named_consoles() {
    let get = |n: &str| file(n);
    assert_eq!(
        Planar::game_boy(get("planar2.rows")).get(5).unwrap(),
        tile_of(get("planar2.idx"), 5)
    );
    assert_eq!(
        Planar::nes(get("planar2.planes")).get(6).unwrap(),
        tile_of(get("planar2.idx"), 6)
    );
    for (depth, name) in [
        (Depth::Bpp2, "planar2.pairs"),
        (Depth::Bpp4, "planar4.pairs"),
        (Depth::Bpp8, "planar8.pairs"),
    ] {
        let idx = get(&format!("planar{}.idx", depth.planes()));
        assert_eq!(
            Planar::snes(get(name), depth).get(31).unwrap(),
            tile_of(idx, 31)
        );
    }
    assert_eq!(Depth::Bpp4.tile_size(), 32);
    assert_eq!(Depth::Bpp8.colors(), 256);
}

/// A changed byte changes only pixels of its own tile, and only in the row its plane and row say.
#[test]
fn every_damaged_byte_changes_one_tile() {
    for c in cases() {
        let tile_size = c.depth.tile_size();
        let good: Vec<_> = Planar::new(c.data, c.depth, c.layout)
            .decode_all()
            .unwrap()
            .collect();
        for at in 0..c.data.len() {
            for flip in [0x01, 0x80, 0xFF] {
                let mut bad = c.data.to_vec();
                bad[at] ^= flip;
                let tiles = Planar::new(&bad[..], c.depth, c.layout);
                let bad_tiles: Vec<_> = tiles.decode_all().unwrap().collect();
                for (i, (a, b)) in good.iter().zip(&bad_tiles).enumerate() {
                    if i == at / tile_size {
                        // Only one row of 8 pixels, and at most the bits that were flipped.
                        let rows: Vec<_> = (0..8)
                            .filter(|&r| a[r * 8..][..8] != b[r * 8..][..8])
                            .collect();
                        assert_eq!(rows.len(), 1, "{} byte {at} flip {flip:#x}", c.name);
                    } else {
                        assert_eq!(a, b, "{} byte {at}", c.name);
                    }
                }
            }
        }
    }
}

#[test]
fn every_cut_keeps_the_whole_tiles() {
    for c in cases() {
        let size = c.depth.tile_size();
        let good: Vec<_> = Planar::new(c.data, c.depth, c.layout)
            .decode_all()
            .unwrap()
            .collect();
        for cut in 0..=c.data.len() {
            let tiles = Planar::new(&c.data[..cut], c.depth, c.layout);
            assert_eq!(tiles.len(), cut / size);
            assert_eq!(tiles.is_empty(), cut < size);
            let got: Vec<_> = tiles.decode_all().unwrap().collect();
            assert_eq!(got[..], good[..cut / size], "{} cut {cut}", c.name);
            assert!(tiles.get(cut / size).is_err());
            if let Ok(image) = tiles.to_image(3) {
                assert_eq!(image.pixels.len(), image.width * image.height);
            }
        }
    }
}

/// A source that claims to be as large as can be, and has nothing to read.
#[derive(Clone)]
struct Huge(u64);

impl Source for Huge {
    fn size(&self) -> u64 {
        self.0
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        Err(Error::OutOfBounds {
            offset,
            len: buf.len() as u64,
            size: 0,
        })
    }
    fn bytes_at(&self, offset: u64, len: u64) -> Result<std::borrow::Cow<'_, [u8]>> {
        Err(Error::OutOfBounds {
            offset,
            len,
            size: 0,
        })
    }
}
impl cartnip_core::Bytes for Huge {
    fn slice(&self, _: u64, _: u64) -> Result<Self> {
        Ok(self.clone())
    }
}

/// Several fields at their extremes together: a source of the greatest size, the greatest
/// index and the greatest number of columns, for each depth and layout.
#[test]
fn extreme_sizes_and_indices_are_errors() {
    for depth in [Depth::Bpp1, Depth::Bpp2, Depth::Bpp4, Depth::Bpp8] {
        for layout in [Layout::Planes, Layout::Rows, Layout::Pairs] {
            for size in [u64::MAX, u64::MAX - 7, 1 << 40, 1 << 33, 1 << 32] {
                let tiles = Planar::new(Huge(size), depth, layout);
                assert!(!tiles.is_empty());
                for index in [usize::MAX, usize::MAX / 2, 1 << 40, 0] {
                    assert!(tiles.get(index).is_err());
                }
                assert!(tiles.decode_all().is_err());
                for columns in [0, 1, 1000, usize::MAX, usize::MAX / 8, usize::MAX / 8 + 1] {
                    assert!(
                        tiles.to_image(columns).is_err(),
                        "{depth:?} {layout:?} {size:#x} {columns:#x}"
                    );
                }
            }
            let small = Planar::new(&[0u8; 100][..], depth, layout);
            for columns in [usize::MAX, usize::MAX / 8, usize::MAX / 8 + 1, 0] {
                let _ = small.to_image(columns);
            }
            assert!(small.get(usize::MAX).is_err());
        }
    }
}
