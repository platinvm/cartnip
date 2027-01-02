//! Tiles stored as bitplanes: the Game Boy, the NES, the SNES and the consoles that work like them.
//!
//! A tile is 8 by 8 pixels. Each pixel's colour number is spread over `n` *planes*, one bit in each,
//! and the consoles differ in how the planes are ordered in the file. Like the tiles of
//! `cartnip-tiles`, these have no header, so any bytes can be viewed as tiles:
//!
//! ```
//! use cartnip_planar::Planar;
//!
//! // Game Boy: each row is two bytes, the low plane first. The top bit is the left pixel.
//! let mut data = [0u8; 16];
//! data[0] = 0b1000_0001; // low plane of row 0
//! data[1] = 0b1100_0000; // high plane of row 0
//! let tiles = Planar::game_boy(&data[..]);
//! assert_eq!(tiles.get(0)?[..8], [3, 2, 0, 0, 0, 0, 0, 1]);
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! The result is the [`Tile`] of `cartnip-tiles`, so it goes into the same images.
//!
//! # What was checked, and what was not
//!
//! Every combination of depth and layout was compared with files written by other programs from
//! the same random indexed pictures: 1 and 2 bits by RGBDS 1.0.5 `rgbgfx` (Game Boy), 2, 4 and 8
//! bits by SuperFamiconv 0.12.0-beta4 (Game Boy and SNES, and Master System for the layout by
//! rows), and all layouts and depths by `pilbmp2nes.py` of the nrom-template project (NES, Game
//! Boy, Master System, SNES and PC Engine plane maps). See the pull request for commits and
//! command lines. Every byte of four real Game Boy and Game Boy Color ROMs (read only, 393,216
//! tiles, of which few are graphics) was read as 2 bit tiles, and `rgbgfx`, given the pixels
//! that came out, wrote back exactly the bytes of the ROMs. Damaged data gives other pixels in the
//! one tile and row it is in, and nothing else. A cut keeps its whole tiles and ignores what is left
//! of the last one. A source that claims any size but cannot deliver it, with any index or number of columns, gives an
//! error before anything is allocated for it.
//!
//! Not checked: the pixel order "least significant bit is the left pixel" (Virtual Boy and some
//! other consoles), which this crate does not read; tiles that are not 8 by 8; chunky or packed
//! formats (`cartnip-tiles` reads 4 and 8 bits per pixel of those); real tile sets of other
//! consoles than the Game Boy; maps, flips and palettes, which are not part of the tile data. The
//! 3 and 5 to 7 plane formats that some consoles use are not supported.
#![no_std]

extern crate alloc;

use alloc::vec;
use cartnip_core::{Bytes, Error, Result};
pub use cartnip_tiles::{IndexedImage, Tile};

/// The number of bit planes, which is the bits per pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Depth {
    /// 1 bit: 2 colours, 8 bytes per tile.
    Bpp1,
    /// 2 bits: 4 colours, 16 bytes per tile.
    Bpp2,
    /// 4 bits: 16 colours, 32 bytes per tile.
    Bpp4,
    /// 8 bits: 256 colours, 64 bytes per tile.
    Bpp8,
}

impl Depth {
    /// How many bit planes a tile has.
    #[must_use]
    pub const fn planes(self) -> usize {
        match self {
            Depth::Bpp1 => 1,
            Depth::Bpp2 => 2,
            Depth::Bpp4 => 4,
            Depth::Bpp8 => 8,
        }
    }

    /// Colours in one palette: 2, 4, 16 or 256.
    #[must_use]
    pub const fn colors(self) -> usize {
        1 << self.planes()
    }

    /// Bytes in one 8x8 tile: one byte per plane and row.
    #[must_use]
    pub const fn tile_size(self) -> usize {
        self.planes() * 8
    }
}

/// How the planes of a tile follow each other.
///
/// With one plane all three are the same, and with two the second and third are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Layout {
    /// All the rows of plane 0, then all the rows of plane 1, and so on. The NES.
    Planes,
    /// The bytes of every plane for row 0, then for row 1, and so on. The Game Boy, and the Master
    /// System with four planes.
    Rows,
    /// Like [`Rows`](Layout::Rows) for each pair of planes (0 and 1, then 2 and 3, ...), one pair
    /// after the other. The SNES and the PC Engine.
    Pairs,
}

impl Layout {
    /// Where the byte of `plane` in `row` is, counted from the start of the tile.
    const fn offset(self, depth: Depth, plane: usize, row: usize) -> usize {
        let n = depth.planes();
        match self {
            Layout::Planes => plane * 8 + row,
            Layout::Rows => row * n + plane,
            Layout::Pairs => {
                let width = if n < 2 { n } else { 2 };
                plane / 2 * 8 * width + row * width + plane % 2
            }
        }
    }
}

/// A list of 8x8 bitplane tiles.
#[derive(Debug, Clone, Copy)]
pub struct Planar<B> {
    data: B,
    depth: Depth,
    layout: Layout,
}

impl<B: Bytes> Planar<B> {
    /// Views bytes as tiles. A trailing partial tile is ignored.
    pub fn new(data: B, depth: Depth, layout: Layout) -> Self {
        Planar {
            data,
            depth,
            layout,
        }
    }

    /// The Game Boy and Game Boy Color: 2 bits, two bytes per row.
    pub fn game_boy(data: B) -> Self {
        Self::new(data, Depth::Bpp2, Layout::Rows)
    }

    /// The NES: 2 bits, the whole low plane first.
    pub fn nes(data: B) -> Self {
        Self::new(data, Depth::Bpp2, Layout::Planes)
    }

    /// The SNES: 2, 4 or 8 bits, pairs of planes.
    pub fn snes(data: B, depth: Depth) -> Self {
        Self::new(data, depth, Layout::Pairs)
    }

    /// Number of complete tiles.
    pub fn len(&self) -> usize {
        let count = self.data.size() / self.depth.tile_size() as u64;
        usize::try_from(count).unwrap_or(usize::MAX)
    }

    /// Whether there are no complete tiles.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Bits per pixel.
    pub fn depth(&self) -> Depth {
        self.depth
    }

    /// How the planes are ordered.
    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// Decodes one tile.
    pub fn get(&self, index: usize) -> Result<Tile> {
        let size = self.depth.tile_size() as u64;
        let raw = self
            .data
            .bytes_at((index as u64).saturating_mul(size), size)?;
        Ok(decode(&raw, self.depth, self.layout))
    }

    /// Decodes the tiles one by one. Data in memory is borrowed.
    pub fn decode_all(&self) -> Result<impl Iterator<Item = Tile> + '_> {
        let (data, depth, layout) = (self.data.read_all()?, self.depth, self.layout);
        let size = depth.tile_size();
        Ok((0..self.len()).map(move |i| decode(&data[i * size..][..size], depth, layout)))
    }

    /// Lays the tiles out left to right, `columns` per row. Missing tiles are left as index 0.
    pub fn to_image(&self, columns: usize) -> Result<IndexedImage> {
        if columns == 0 {
            return Err(Error::Invalid("an image needs at least one column"));
        }
        // More columns than tiles would only add empty space.
        let columns = columns.min(self.len().max(1));
        let rows = self.len().div_ceil(columns);
        let too_big = Error::Unsupported("image is too large");
        let width = columns.checked_mul(8).ok_or(too_big)?;
        let height = rows.checked_mul(8).ok_or(too_big)?;
        // The data is read before the pixels are allocated, so a source that cannot deliver what
        // it claims to hold fails without the allocation.
        let tiles = self.decode_all()?;
        let mut pixels = vec![0; width.checked_mul(height).ok_or(too_big)?];
        for (i, tile) in tiles.enumerate() {
            let origin = i / columns * width * 8 + i % columns * 8;
            for (y, row) in tile.chunks_exact(8).enumerate() {
                pixels[origin + y * width..][..8].copy_from_slice(row);
            }
        }
        Ok(IndexedImage {
            width,
            height,
            pixels,
        })
    }

    /// The underlying bytes.
    pub fn into_inner(self) -> B {
        self.data
    }
}

/// Decodes the bytes of one tile, which are `depth.tile_size()` long.
fn decode(raw: &[u8], depth: Depth, layout: Layout) -> Tile {
    let mut tile = [0u8; 64];
    for plane in 0..depth.planes() {
        for row in 0..8 {
            let bits = raw[layout.offset(depth, plane, row)];
            for x in 0..8 {
                tile[row * 8 + x] |= (bits >> (7 - x) & 1) << plane;
            }
        }
    }
    tile
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_cover_the_tile_once() {
        for depth in [Depth::Bpp1, Depth::Bpp2, Depth::Bpp4, Depth::Bpp8] {
            for layout in [Layout::Planes, Layout::Rows, Layout::Pairs] {
                let mut seen = [false; 64];
                for plane in 0..depth.planes() {
                    for row in 0..8 {
                        let at = layout.offset(depth, plane, row);
                        assert!(!seen[at], "{depth:?} {layout:?}");
                        seen[at] = true;
                    }
                }
                assert!(seen[..depth.tile_size()].iter().all(|&s| s));
            }
        }
    }

    #[test]
    fn the_same_byte_means_a_different_plane() {
        // Plane 3 of row 3 is byte 23 of an SNES tile, 15 of a Master System tile, 27 of a NES-like one.
        for (layout, at) in [
            (Layout::Pairs, 23),
            (Layout::Rows, 15),
            (Layout::Planes, 27),
        ] {
            let mut data = [0u8; 32];
            data[at] = 0xFF;
            let tile = Planar::new(&data[..], Depth::Bpp4, layout).get(0).unwrap();
            for (i, &pixel) in tile.iter().enumerate() {
                assert_eq!(pixel, if i / 8 == 3 { 8 } else { 0 }, "{layout:?} {i}");
            }
        }
    }

    #[test]
    fn images_place_tiles_in_rows() {
        let mut data = [0u8; 16 * 3];
        data[16] = 0x80; // tile 1, top left pixel
        data[32 + 15] = 1; // tile 2, bottom row, last pixel
        let image = Planar::game_boy(&data[..]).to_image(2).unwrap();
        assert_eq!((image.width, image.height), (16, 16));
        assert_eq!(image.pixels[8], 1);
        assert_eq!(image.pixels[15 * 16 + 7], 2);
        assert!(Planar::game_boy(&data[..]).to_image(0).is_err());
    }
}
