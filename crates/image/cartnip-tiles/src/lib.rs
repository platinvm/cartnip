//! Tiles and tile map entries as the GBA and DS 2D hardware reads them.
//!
//! Neither has a header, so any bytes can be viewed as either:
//!
//! ```
//! use cartnip_tiles::{Depth, Tiles};
//!
//! let rom = [0x21u8; 64];
//! let tiles = Tiles::new(&rom[..], Depth::Bpp4);
//! assert_eq!(tiles.len(), 2);
//! assert_eq!(tiles.get(0)?[..2], [1, 2]); // low nibble is the left pixel
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! Compared with ndspy, but not tried on real files. Every byte is valid tile data, so only
//! indices and sizes can be wrong. [`MapEntry`] is the 16-bit text-mode entry only: the one-byte
//! entries of affine screens are read by `cartnip-nscr`, as a tile number. Not handled: affine
//! maps beyond that, palette numbers when applying a palette to an image (pass the right 16
//! colours), and reading the depth code of a DS file other than through [`Depth::from_nitro`].
#![no_std]

extern crate alloc;

use alloc::{borrow::Cow, vec, vec::Vec};
use cartnip_bgr555::Palette;
use cartnip_core::{Bytes, Error, Result};

/// Bits per pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Depth {
    /// 16 colours, two pixels per byte.
    Bpp4,
    /// 256 colours, one pixel per byte.
    Bpp8,
}

impl Depth {
    /// Translates the number DS files use for a depth: 3 or 4.
    pub fn from_nitro(code: u32) -> Result<Self> {
        match code {
            3 => Ok(Depth::Bpp4),
            4 => Ok(Depth::Bpp8),
            _ => Err(Error::Invalid("colour depth")),
        }
    }

    /// Colours in one palette for this depth: 16 or 256.
    #[must_use]
    pub const fn colors(self) -> usize {
        match self {
            Depth::Bpp4 => 16,
            Depth::Bpp8 => 256,
        }
    }

    /// Bytes in one 8x8 tile.
    #[must_use]
    pub const fn tile_size(self) -> usize {
        match self {
            Depth::Bpp4 => 32,
            Depth::Bpp8 => 64,
        }
    }
}

/// An 8x8 tile as palette indices, row by row.
pub type Tile = [u8; 64];

/// A list of 8x8 tiles.
#[derive(Debug, Clone, Copy)]
pub struct Tiles<B> {
    data: B,
    depth: Depth,
}

impl<B: Bytes> Tiles<B> {
    /// Views bytes as tiles. A trailing partial tile is ignored.
    pub fn new(data: B, depth: Depth) -> Self {
        Tiles { data, depth }
    }

    /// Number of complete tiles.
    pub fn len(&self) -> usize {
        (self.data.size() / self.depth.tile_size() as u64) as usize
    }

    /// Whether there are no complete tiles.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Bits per pixel.
    pub fn depth(&self) -> Depth {
        self.depth
    }

    /// Decodes one tile.
    pub fn get(&self, index: usize) -> Result<Tile> {
        let at = (index as u64).saturating_mul(self.depth.tile_size() as u64);
        match self.depth {
            Depth::Bpp8 => self.data.array_at(at),
            Depth::Bpp4 => Ok(unpack_tile(&self.data.array_at::<32>(at)?)),
        }
    }

    /// Decodes the tile that starts at a byte of the data, or `None` if it does not fit there. Sprites can have
    /// tiles of 256 colours that start halfway through another.
    pub fn at_byte(&self, offset: u64) -> Result<Option<Tile>> {
        let size = self.depth.tile_size() as u64;
        if offset > self.data.size().saturating_sub(size) || size > self.data.size() {
            return Ok(None);
        }
        Tiles::new(self.data.slice(offset, size)?, self.depth)
            .get(0)
            .map(Some)
    }

    /// Decodes tiles one by one. Data in memory is borrowed.
    pub fn decode_all(&self) -> Result<impl Iterator<Item = Tile> + '_> {
        let (data, depth) = (self.data.read_all()?, self.depth);
        Ok((0..self.len()).map(move |i| decode(&data, depth, i)))
    }

    /// Lays the tiles out left to right, `columns` per row. Missing tiles are left as index 0.
    pub fn to_image(&self, columns: usize) -> Result<IndexedImage> {
        if columns == 0 {
            return Err(Error::Invalid("an image needs at least one column"));
        }
        // More columns than tiles would only add empty space.
        let columns = columns.min(self.len().max(1));
        let rows = self.len().div_ceil(columns);
        let width = columns * 8;
        let mut pixels = vec![0; width * rows * 8];
        let data = self.data.read_all()?;
        for i in 0..self.len() {
            let tile = decode(&data, self.depth, i);
            let origin = i / columns * width * 8 + i % columns * 8;
            for (y, row) in tile.chunks_exact(8).enumerate() {
                pixels[origin + y * width..][..8].copy_from_slice(row);
            }
        }
        Ok(IndexedImage {
            width,
            height: rows * 8,
            pixels,
        })
    }

    /// The underlying bytes.
    pub fn into_inner(self) -> B {
        self.data
    }
}

#[inline]
fn decode(data: &[u8], depth: Depth, index: usize) -> Tile {
    let size = depth.tile_size();
    let raw = &data[index * size..][..size];
    let mut tile = [0; 64];
    match depth {
        Depth::Bpp8 => tile.copy_from_slice(raw),
        Depth::Bpp4 => unpack(raw, &mut tile),
    }
    tile
}

fn unpack_tile(raw: &[u8; 32]) -> Tile {
    let mut tile = [0; 64];
    unpack(raw, &mut tile);
    tile
}

#[inline]
fn unpack(raw: &[u8], out: &mut [u8]) {
    for (pair, &byte) in out.chunks_exact_mut(2).zip(raw) {
        pair[0] = byte & 0xF;
        pair[1] = byte >> 4;
    }
}

/// Unpacks pixels stored row by row instead of in tiles.
#[must_use]
pub fn unpack_linear(data: &[u8], depth: Depth) -> Cow<'_, [u8]> {
    match depth {
        Depth::Bpp8 => Cow::Borrowed(data),
        Depth::Bpp4 => {
            let mut out = vec![0; data.len() * 2];
            unpack(data, &mut out);
            Cow::Owned(out)
        }
    }
}

/// Palette indices, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedImage {
    /// Pixels per row.
    pub width: usize,
    /// Number of rows.
    pub height: usize,
    /// `width * height` palette indices.
    pub pixels: Vec<u8>,
}

impl IndexedImage {
    /// Applies a palette. Index 0 becomes transparent, as on the hardware, and indices past
    /// the end of the palette become opaque black.
    pub fn to_rgba8<B: Bytes>(&self, palette: &Palette<B>) -> Result<Vec<u8>> {
        let mut table = [[0, 0, 0, 255]; 256];
        for (slot, color) in table.iter_mut().zip(palette.colors()?) {
            let [r, g, b] = color.to_rgb8();
            *slot = [r, g, b, 255];
        }
        table[0][3] = 0;
        let mut out = Vec::with_capacity(self.pixels.len() * 4);
        for &index in &self.pixels {
            out.extend_from_slice(&table[usize::from(index)]);
        }
        Ok(out)
    }
}

/// One cell of a text-mode tile map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct MapEntry(pub u16);

impl MapEntry {
    /// Which tile to draw.
    #[must_use]
    pub const fn tile(self) -> u16 {
        self.0 & 0x3FF
    }
    /// Whether the tile is mirrored left to right.
    #[must_use]
    pub const fn flip_x(self) -> bool {
        self.0 & 0x400 != 0
    }
    /// Whether the tile is mirrored top to bottom.
    #[must_use]
    pub const fn flip_y(self) -> bool {
        self.0 & 0x800 != 0
    }
    /// Which 16-colour palette to use.
    #[must_use]
    pub const fn palette(self) -> u8 {
        (self.0 >> 12) as u8
    }
    /// Mirrors a tile the way this entry asks for.
    #[must_use]
    pub fn apply(self, tile: &Tile) -> Tile {
        let flip = if self.flip_x() { 7 } else { 0 } | if self.flip_y() { 56 } else { 0 };
        core::array::from_fn(|i| tile[i ^ flip])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_places_tiles_in_rows() {
        let mut data = [0u8; 64 * 3];
        data[64] = 7; // tile 1, top left
        data[128 + 63] = 9; // tile 2, bottom right
        let image = Tiles::new(&data[..], Depth::Bpp8).to_image(2).unwrap();
        assert_eq!((image.width, image.height), (16, 16));
        assert_eq!(image.pixels[8], 7);
        assert_eq!(image.pixels[15 * 16 + 7], 9);
    }

    #[test]
    fn a_tile_at_a_byte() {
        let data: [u8; 96] = core::array::from_fn(|i| i as u8);
        let tiles = Tiles::new(&data[..], Depth::Bpp8);
        assert_eq!(tiles.at_byte(32).unwrap().unwrap()[..], data[32..]);
        assert_eq!(tiles.at_byte(33).unwrap(), None);
        assert_eq!(tiles.at_byte(u64::MAX).unwrap(), None);
        assert_eq!(
            Tiles::new(&data[..8], Depth::Bpp4).at_byte(0).unwrap(),
            None
        );
    }

    #[test]
    fn transparency_and_missing_colors() {
        let image = IndexedImage {
            width: 3,
            height: 1,
            pixels: vec![0, 1, 9],
        };
        let palette = Palette::new(&[0, 0, 0x1F, 0][..]);
        assert_eq!(
            image.to_rgba8(&palette).unwrap(),
            [0, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 255]
        );
    }

    #[test]
    fn map_entry_fields_and_flips() {
        let entry = MapEntry(0xA000 | 0x400 | 0x123);
        assert_eq!((entry.tile(), entry.palette()), (0x123, 10));
        let tile: Tile = core::array::from_fn(|i| i as u8);
        assert_eq!(entry.apply(&tile)[..3], [7, 6, 5]);
        assert_eq!(MapEntry(0xC00).apply(&tile)[0], 63);
    }

    #[test]
    fn huge_index_is_an_error() {
        assert!(Tiles::new(&[0u8; 64][..], Depth::Bpp4)
            .get(usize::MAX)
            .is_err());
    }
}
