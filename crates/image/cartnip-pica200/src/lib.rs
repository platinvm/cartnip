//! Textures as the PICA200, the 3DS's GPU, reads them.
//!
//! Pixels are stored in 8x8 tiles, in Z-order within each tile. There is no header, so the
//! size and format must come from elsewhere: a BCLIM footer, a CGFX texture, a CTPK entry. The
//! numbers of [`TextureFormat`] are the GPU's own; some containers number the formats differently.
//!
//! ```
//! use cartnip_pica200::{decode, TextureFormat};
//!
//! let red = [0x00, 0xF8].repeat(64); // one 8x8 tile of RGB565
//! let image = decode(&red, 8, 8, TextureFormat::Rgb565)?;
//! assert_eq!(image[..4], [255, 0, 0, 255]);
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! # Choices the formats leave open
//!
//! - Alpha-only formats (`A8`, `A4`) give white with that alpha, as an image. The GPU itself
//!   samples them as black with that alpha.
//! - `Hilo8` gives red and green and a blue of 0.
//! - 4-bit values are scaled to 8 bits by 17, 5-bit and 6-bit ones by repeating their top bits.
//!
//! # What was checked, and what was not
//!
//! Random data for all 14 formats, 16x32 pixels each, was decoded by two independent
//! implementations, see `tools/make_fixtures.py`: 3DSkit (`py3DSkit/graphx.py`), for every format
//! but `Rgba8` and `A4`, and pk3DS (`BCLIM.cs`), for every format but the two ETC1 ones and `Rgb8`.
//! They agree with this crate pixel by pixel, except where they round or scale differently (the
//! tests say how). The byte order of each format and the tile order were also read in Citra's
//! `texture_decode.cpp` and `color.h`. ETC1 blocks, and their order in a tile, are checked only
//! through 3DSkit, and the block itself through texture2ddecoder in `cartnip-etc1`.
//!
//! The real textures in a Pokemon X ROM (2656 BCLIM images, decoded through `cartnip-bclim`) agree
//! too: 649 with pk3DS (L8, L4, LA4, LA8, RGB565, RGBA5551, RGBA4 and RGBA8) and 244 with 3DSkit
//! (ETC1, ETC1A4 and RGB8), the rest being palette images that do not use this crate's formats. No
//! real file has `A8`, `A4` or `Hilo8`, so those are checked by the random data only.
//!
//! Not checked: the GPU's own view of `A8`, `A4` and `Hilo8` (see above); ETC1 blocks whose
//! differential colours leave the 5-bit range, which the implementations disagree about; textures
//! with a size that is not a multiple of 8, which this crate refuses. Damaged data cannot fail
//! except by being too short: every byte value decodes to something.
#![no_std]

extern crate alloc;

use alloc::{vec, vec::Vec};
use cartnip_core::{Error, Result};

/// A pixel format. The numbers are the GPU's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextureFormat {
    /// 8 bits each of red, green, blue and alpha, stored as alpha, blue, green, red.
    Rgba8 = 0,
    /// 8 bits each of red, green and blue, stored as blue, green, red.
    Rgb8 = 1,
    /// 5 bits of red, green and blue, and 1 of alpha.
    Rgba5551 = 2,
    /// 5 bits of red, 6 of green and 5 of blue.
    Rgb565 = 3,
    /// 4 bits each of red, green, blue and alpha.
    Rgba4 = 4,
    /// Luminance and alpha, 8 bits each: alpha first.
    La8 = 5,
    /// Two 8-bit channels, for normal maps: green first, then red. Blue is 0.
    Hilo8 = 6,
    /// Luminance only.
    L8 = 7,
    /// Alpha only. Decodes to white with that alpha.
    A8 = 8,
    /// Luminance in the high 4 bits and alpha in the low 4.
    La4 = 9,
    /// Luminance only, 4 bits, the first pixel in the low half of a byte.
    L4 = 10,
    /// Alpha only, 4 bits, the first pixel in the low half of a byte. Decodes to white.
    A4 = 11,
    /// ETC1 blocks, stored as little-endian words.
    Etc1 = 12,
    /// ETC1 with 4 bits of alpha per pixel.
    Etc1A4 = 13,
}

impl TextureFormat {
    /// Looks up the GPU's number for a format.
    #[must_use]
    pub fn from_gpu(code: u32) -> Option<Self> {
        use TextureFormat::*;
        const ALL: [TextureFormat; 14] = [
            Rgba8, Rgb8, Rgba5551, Rgb565, Rgba4, La8, Hilo8, L8, A8, La4, L4, A4, Etc1, Etc1A4,
        ];
        ALL.get(usize::try_from(code).ok()?).copied()
    }

    /// Bits per pixel.
    #[must_use]
    pub const fn bits(self) -> usize {
        use TextureFormat::*;
        match self {
            Rgba8 => 32,
            Rgb8 => 24,
            Rgba5551 | Rgb565 | Rgba4 | La8 | Hilo8 => 16,
            L8 | A8 | La4 | Etc1A4 => 8,
            L4 | A4 | Etc1 => 4,
        }
    }

    /// Bytes needed for a texture, or `None` if that overflows.
    #[must_use]
    pub fn size_of(self, width: usize, height: usize) -> Option<usize> {
        // Counting whole tiles keeps this exact.
        (width / 8)
            .checked_mul(height / 8)?
            .checked_mul(self.bits() * 8)
    }
}

/// Position in a tile, as `y * 8 + x`, of each stored pixel.
const Z_ORDER: [u8; 64] = {
    let mut table = [0; 64];
    let mut i = 0;
    while i < 64 {
        let x = i & 1 | i >> 1 & 2 | i >> 2 & 4;
        let y = i >> 1 & 1 | i >> 2 & 2 | i >> 3 & 4;
        table[i] = (y * 8 + x) as u8;
        i += 1;
    }
    table
};

type TileImage = [[u8; 4]; 64];

/// Decodes a texture to RGBA, 8 bits per channel, top row first as stored.
///
/// `width` and `height` are the stored size and must be multiples of 8. Extra data is ignored.
pub fn decode(data: &[u8], width: usize, height: usize, format: TextureFormat) -> Result<Vec<u8>> {
    if width % 8 != 0 || height % 8 != 0 {
        return Err(Error::Invalid("texture size is not a multiple of 8"));
    }
    let size = format
        .size_of(width, height)
        .ok_or(Error::Invalid("texture size"))?;
    let data = data.get(..size).ok_or(Error::OutOfBounds {
        offset: 0,
        len: size as u64,
        size: data.len() as u64,
    })?;
    if size == 0 {
        return Ok(Vec::new());
    }
    let stride = width * 4;
    let mut out = vec![0; stride * height];
    let mut tile: TileImage = [[0; 4]; 64];
    for (i, raw) in data.chunks_exact(format.bits() * 8).enumerate() {
        decode_tile(raw, format, &mut tile);
        let origin = i / (width / 8) * 8 * stride + i % (width / 8) * 32;
        for (y, row) in tile.chunks_exact(8).enumerate() {
            out[origin + y * stride..][..32].copy_from_slice(row.as_flattened());
        }
    }
    Ok(out)
}

/// Keeps the top left `width` x `height` pixels of a decoded image `stored_width` wide.
///
/// Textures are padded to sizes the GPU accepts; this removes the padding.
#[must_use]
pub fn crop(image: &[u8], stored_width: usize, width: usize, height: usize) -> Vec<u8> {
    image
        .chunks_exact((stored_width * 4).max(1))
        .take(height)
        .flat_map(|row| &row[..width.min(stored_width) * 4])
        .copied()
        .collect()
}

fn decode_tile(raw: &[u8], format: TextureFormat, out: &mut TileImage) {
    use TextureFormat::*;
    #[inline(always)]
    fn each<const N: usize>(raw: &[u8], out: &mut TileImage, f: impl Fn([u8; N]) -> [u8; 4]) {
        for (pixel, &at) in raw.chunks_exact(N).zip(&Z_ORDER) {
            let mut bytes = [0; N];
            bytes.copy_from_slice(pixel);
            out[usize::from(at)] = f(bytes);
        }
    }
    #[inline(always)]
    fn nibbles(raw: &[u8], out: &mut TileImage, f: impl Fn(u8) -> [u8; 4]) {
        let values = raw.iter().flat_map(|b| [b & 0xF, b >> 4]);
        for (value, &at) in values.zip(&Z_ORDER) {
            out[usize::from(at)] = f(value * 17);
        }
    }
    let five = |v: u16| ((v & 31) << 3 | (v & 31) >> 2) as u8;
    let six = |v: u16| ((v & 63) << 2 | (v & 63) >> 4) as u8;
    let four = |v: u16| (v & 15) as u8 * 17;
    match format {
        Rgba8 => each(raw, out, |[a, b, g, r]| [r, g, b, a]),
        Rgb8 => each(raw, out, |[b, g, r]| [r, g, b, 255]),
        Rgba5551 => each(raw, out, |p| {
            let v = u16::from_le_bytes(p);
            [
                five(v >> 11),
                five(v >> 6),
                five(v >> 1),
                (v & 1) as u8 * 255,
            ]
        }),
        Rgb565 => each(raw, out, |p| {
            let v = u16::from_le_bytes(p);
            [five(v >> 11), six(v >> 5), five(v), 255]
        }),
        Rgba4 => each(raw, out, |p| {
            let v = u16::from_le_bytes(p);
            [four(v >> 12), four(v >> 8), four(v >> 4), four(v)]
        }),
        La8 => each(raw, out, |[a, l]| [l, l, l, a]),
        Hilo8 => each(raw, out, |[g, r]| [r, g, 0, 255]),
        L8 => each(raw, out, |[l]| [l, l, l, 255]),
        A8 => each(raw, out, |[a]| [255, 255, 255, a]),
        La4 => each(raw, out, |[v]| {
            let l = (v >> 4) * 17;
            [l, l, l, (v & 15) * 17]
        }),
        L4 => nibbles(raw, out, |l| [l, l, l, 255]),
        A4 => nibbles(raw, out, |a| [255, 255, 255, a]),
        Etc1 => etc1_tile(raw, false, out),
        Etc1A4 => etc1_tile(raw, true, out),
    }
}

/// Four 4x4 blocks: top left, top right, bottom left, bottom right. Alpha comes before colour.
fn etc1_tile(raw: &[u8], alpha: bool, out: &mut TileImage) {
    let word = |bytes: &[u8]| {
        bytes
            .iter()
            .rev()
            .fold(0u64, |word, &b| word << 8 | u64::from(b))
    };
    for (i, block) in raw.chunks_exact(if alpha { 16 } else { 8 }).enumerate() {
        let (alphas, color) = if alpha {
            (word(&block[..8]), word(&block[8..]))
        } else {
            (u64::MAX, word(block))
        };
        let origin = (i & 1) * 4 + (i >> 1) * 32;
        for (at, [r, g, b]) in cartnip_etc1::decode_block(color).into_iter().enumerate() {
            let (x, y) = (at % 4, at / 4);
            // Alpha goes down columns, like the colour data.
            let a = (alphas >> ((x * 4 + y) * 4) & 15) as u8 * 17;
            out[origin + y * 8 + x] = [r, g, b, a];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_follow_z_order() {
        let raw: Vec<u8> = (0..64).collect();
        let image = decode(&raw, 8, 8, TextureFormat::L8).unwrap();
        let at = |x: usize, y: usize| image[(y * 8 + x) * 4];
        assert_eq!([at(0, 0), at(1, 0), at(0, 1), at(1, 1)], [0, 1, 2, 3]);
        assert_eq!([at(2, 0), at(4, 0), at(0, 4), at(7, 7)], [4, 16, 32, 63]);
    }

    #[test]
    fn every_format_has_a_consistent_size() {
        for code in 0..14 {
            let format = TextureFormat::from_gpu(code).unwrap();
            assert_eq!(format as u32, code);
            let size = format.size_of(16, 8).unwrap();
            assert_eq!(
                decode(&vec![0x5A; size], 16, 8, format).unwrap().len(),
                16 * 8 * 4
            );
            assert!(decode(&vec![0; size - 1], 16, 8, format).is_err());
        }
        assert_eq!(TextureFormat::from_gpu(14), None);
    }

    #[test]
    fn odd_and_huge_sizes_are_errors() {
        assert!(decode(&[], 12, 8, TextureFormat::L8).is_err());
        assert!(decode(&[], usize::MAX & !7, usize::MAX & !7, TextureFormat::Rgba8).is_err());
        assert!(decode(&[], 0, 1 << 40, TextureFormat::Rgba8)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn crop_removes_padding() {
        let image: Vec<u8> = (0..4 * 4 * 4).collect();
        assert_eq!(crop(&image, 4, 2, 1), [0, 1, 2, 3, 4, 5, 6, 7]);
    }
}
