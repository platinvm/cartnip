//! BCLIM, the image format used by 3DS layouts.
//!
//! The file is the pixel data followed by a 0x28-byte footer (`CLIM`, then `imag` with the size and
//! format), so the footer is found from the end. The pixels are the ones just before it, stored as
//! the GPU reads them: see [`cartnip_pica200`]. Width and height are padded to powers of two
//! (at least 8) in the data.
//!
//! ```
//! use cartnip_bclim::BclimExt;
//!
//! // One 8x8 tile of L8, then the footer.
//! let mut file: Vec<u8> = (0..64).collect();
//! file.extend(b"CLIM\xFF\xFE\x14\0\0\0\x02\x02\x68\0\0\0\x01\0\0\0");
//! file.extend(b"imag\x10\0\0\0\x03\0\x02\0\0\0\0\0\x40\0\0\0");
//! let image = file.as_bclim()?;
//! assert_eq!((image.width(), image.height()), (3, 2));
//! assert_eq!(image.to_rgba8()?.len(), 3 * 2 * 4);
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! # The palette variant
//!
//! Pokemon X and Y store most of their small images (menu icons) as format 7 (RGBA5551) with a
//! palette in the place of the pixels: a `2`, the number of colours, the colours as RGBA5551, then
//! one index per pixel, or two when there are 16 colours or fewer, the first in the low half of a
//! byte. It has no flag, so [`Bclim::palette_len`] and [`Bclim::to_rgba8`] recognise it from the
//! data: a genuine RGBA5551 image that starts with the pixel `0x0002` and then looks like a colour
//! count would be taken for one. The index layout and the low-nibble-first order are those of
//! pk3DS, which gets the colour format wrong (it reads RGB565); RGBA5551 is judged from the real
//! files, where the first colour is always `0xFFFE`, transparent white, and the others have the
//! alpha bit set. Only images at least as wide as they are tall are read: none of the others were
//! seen, and how their indices are laid out is not known.
//!
//! # What was checked, and what was not
//!
//! The pixels of all 14 formats were compared with 3DSkit (`graphx.py`) and pk3DS (`BCLIM.cs`) on
//! files written by our own script, and the palette variant with pk3DS through its palette (see
//! `tools/make_fixtures.py` and `tests/files.rs`). Every BCLIM in the archives and RomFS of a
//! Pokemon X ROM, 2656 of them (326 of them the last image of a pack), decodes without an error:
//! 649 identical to pk3DS (L8, L4, LA4, LA8, RGB565, RGBA5551, RGBA4, RGBA8), 244 identical to
//! 3DSkit (ETC1, ETC1A4, RGB8), and 1763 palette images, of which 1712 agree with pk3DS through the
//! palette. pk3DS cannot read the other 51: it takes 16 colours for 8-bit indices, and reads past
//! the end of some with 17 to 20. The footer is documented by Kinnay's BFLIM page, which is for
//! the Wii U, and nothing else. Damaged and cut files give errors, and the output is never more
//! than 8 times the file.
//!
//! Not checked: a non-zero orientation (the byte after the format: pk3DS rotates or transposes
//! the image for it, 3DSkit treats it differently, and no real file has it), which gives
//! [`Error::Unsupported`]; the other bytes of the footer (version, file size, alignment); big-endian
//! files; the palette variant with other colour formats, or in tall images. Files that are several
//! BCLIMs one after another (some layout archives) give the last one.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};
pub use cartnip_pica200::TextureFormat;

const FOOTER: u64 = 0x28;

/// A BCLIM image.
#[derive(Debug, Clone, Copy)]
pub struct Bclim<B> {
    data: B,
    width: u16,
    height: u16,
    format: TextureFormat,
    orientation: u8,
    palette: Option<u16>,
}

impl<B: Bytes> Format<B> for Bclim<B> {
    fn parse(src: B) -> Result<Self> {
        let at = src
            .size()
            .checked_sub(FOOTER)
            .ok_or(Error::Invalid("too short for a BCLIM"))?;
        let foot: [u8; FOOTER as usize] = src.array_at(at)?;
        src.expect_magic(at, b"CLIM")?;
        src.expect_magic(at + 0x14, b"imag")?;
        match le::u16(&foot, 4) {
            0xFEFF => {}
            0xFFFE => return Err(Error::Unsupported("big-endian BCLIM")),
            _ => return Err(Error::Invalid("byte order mark")),
        }
        if le::u16(&foot, 6) != 0x14 || le::u32(&foot, 0x18) != 0x10 {
            return Err(Error::Invalid("BCLIM header sizes"));
        }
        let (width, height) = (le::u16(&foot, 0x1C), le::u16(&foot, 0x1E));
        if width == 0 || height == 0 {
            return Err(Error::Invalid("BCLIM has no pixels"));
        }
        use TextureFormat::*;
        // Numbered differently from the GPU's own formats.
        let format = match foot[0x20] {
            0 => L8,
            1 => A8,
            2 => La4,
            3 => La8,
            4 => Hilo8,
            5 => Rgb565,
            6 => Rgb8,
            7 => Rgba5551,
            8 => Rgba4,
            9 => Rgba8,
            10 => Etc1,
            11 => Etc1A4,
            12 => L4,
            13 => A4,
            _ => return Err(Error::Unsupported("BCLIM pixel format")),
        };
        // The data ends where the footer begins.
        let size = u64::from(le::u32(&foot, 0x24));
        let start = at
            .checked_sub(size)
            .ok_or(Error::Invalid("BCLIM data is larger than the file"))?;
        let data = src.slice(start, size)?;
        let palette = if format == Rgba5551 {
            palette_len(&data)?
        } else {
            None
        };
        Ok(Bclim {
            data,
            width,
            height,
            format,
            orientation: foot[0x21],
            palette,
        })
    }
}

/// The number of colours, if the data starts like the palette variant and has room for the
/// indices of a 1-pixel-wide image of any size (more is checked when decoding).
fn palette_len<B: Bytes>(data: &B) -> Result<Option<u16>> {
    let Ok(head) = data.array_at::<4>(0) else {
        return Ok(None);
    };
    let count = le::u16(&head, 2);
    let fits = 4 + 2 * u64::from(count) <= data.size();
    Ok((le::u16(&head, 0) == 2 && (1..=256).contains(&count) && fits).then_some(count))
}

impl<B: Bytes> Probe<B> for Bclim<B> {
    fn probe(src: &B) -> Confidence {
        match Bclim::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(Error::Unsupported(_)) => Confidence::Likely,
            Err(_) => Confidence::No,
        }
    }
}

impl<B: Bytes> Bclim<B> {
    /// Width in pixels.
    pub fn width(&self) -> u16 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u16 {
        self.height
    }

    /// Pixel format.
    pub fn format(&self) -> TextureFormat {
        self.format
    }

    /// The orientation byte, 0 for an image as stored. Other values are not decoded.
    pub fn orientation(&self) -> u8 {
        self.orientation
    }

    /// The number of colours, if this is the palette variant of Pokemon X and Y.
    pub fn palette_len(&self) -> Option<u16> {
        self.palette
    }

    /// Width and height with padding: the next powers of two, at least 8.
    pub fn stored_size(&self) -> (usize, usize) {
        let pad = |n: u16| usize::from(n).next_power_of_two().max(8);
        (pad(self.width), pad(self.height))
    }

    /// The pixels as stored.
    pub fn data(&self) -> &B {
        &self.data
    }

    /// Decodes to RGBA, 8 bits per channel, without the padding.
    pub fn to_rgba8(&self) -> Result<Vec<u8>> {
        if self.orientation != 0 {
            return Err(Error::Unsupported("BCLIM orientation"));
        }
        let (width, height) = self.stored_size();
        let data = self.data.read_all()?;
        let image = match self.palette {
            Some(count) => {
                // Images taller than wide, as written, are not read, whatever they are padded to.
                if self.width < self.height {
                    return Err(Error::Unsupported("palette image taller than it is wide"));
                }
                decode_palette(&data, count.into(), width, height)?
            }
            None => cartnip_pica200::decode(&data, width, height, self.format)?,
        };
        Ok(cartnip_pica200::crop(
            &image,
            width,
            self.width.into(),
            self.height.into(),
        ))
    }
}

fn decode_palette(data: &[u8], count: usize, width: usize, height: usize) -> Result<Vec<u8>> {
    let colors = &data[4..4 + 2 * count];
    let indices = &data[4 + 2 * count..];
    // Two indices to a byte up to 16 colours: shown to the tile decoder as 4-bit luminance, which
    // is 17 times the index, and as 8-bit luminance otherwise.
    let (format, divisor) = if count <= 16 {
        (TextureFormat::L4, 17)
    } else {
        (TextureFormat::L8, 1)
    };
    let mut image = cartnip_pica200::decode(indices, width, height, format)?;
    for pixel in image.chunks_exact_mut(4) {
        let index = usize::from(pixel[0] / divisor);
        let color = colors
            .get(index * 2..index * 2 + 2)
            .ok_or(Error::Invalid("palette index is outside the palette"))?;
        pixel.copy_from_slice(&rgba5551(le::u16(color, 0)));
    }
    Ok(image)
}

fn rgba5551(value: u16) -> [u8; 4] {
    let five = |v: u16| ((v & 31) << 3 | (v & 31) >> 2) as u8;
    [
        five(value >> 11),
        five(value >> 6),
        five(value >> 1),
        (value & 1) as u8 * 255,
    ]
}

/// Adds [`as_bclim`](BclimExt::as_bclim) to any bytes.
pub trait BclimExt: Bytes {
    /// Interprets these bytes as a BCLIM image.
    #[allow(clippy::wrong_self_convention)]
    fn as_bclim(self) -> Result<Bclim<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> BclimExt for B {}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use cartnip_core::Source;

    fn footer(width: u16, height: u16, format: u8, size: u32) -> Vec<u8> {
        let mut foot =
            Vec::from(*b"CLIM\xFF\xFE\x14\0\0\0\x02\x02\x68\0\0\0\x01\0\0\0imag\x10\0\0\0");
        foot.extend(width.to_le_bytes());
        foot.extend(height.to_le_bytes());
        foot.extend([format, 0, 0, 0]);
        foot.extend(size.to_le_bytes());
        foot
    }

    #[test]
    fn padding_is_removed() {
        let mut data: Vec<u8> = (0..64).collect();
        data.extend(footer(3, 2, 0, 64));
        let clim = data.as_bclim().unwrap();
        assert_eq!(
            (clim.width(), clim.height(), clim.format()),
            (3, 2, TextureFormat::L8)
        );
        let gray: Vec<u8> = clim.to_rgba8().unwrap().chunks(4).map(|p| p[0]).collect();
        assert_eq!(gray, [0, 1, 4, 2, 3, 6]);
    }

    #[test]
    fn data_is_the_bytes_before_the_footer() {
        // Something else in front (a name table, the earlier image of a pack): not the pixels.
        let mut data = std::vec![0xEE; 100];
        data.extend(0..64);
        data.extend(footer(8, 8, 0, 64));
        let clim = data.as_bclim().unwrap();
        assert_eq!(clim.data().size(), 64);
        assert_eq!(clim.to_rgba8().unwrap()[4], 1);
    }

    #[test]
    fn palette_of_few_colours_has_two_indices_to_a_byte() {
        // 3 colours: transparent white, red, blue. 8x8, so 32 bytes of indices.
        let mut data = std::vec![2, 0, 3, 0, 0xFE, 0xFF, 0x01, 0xF8, 0x3F, 0x00];
        data.extend((0..32).map(|i| if i == 0 { 0x21 } else { 0 }));
        let size = data.len() as u32;
        data.extend(footer(8, 8, 7, size));
        let clim = data.as_bclim().unwrap();
        assert_eq!(clim.palette_len(), Some(3));
        let image = clim.to_rgba8().unwrap();
        assert_eq!(image[..4], [255, 0, 0, 255]);
        assert_eq!(image[4..8], [0, 0, 255, 255]);
        assert_eq!(image[8..12], [255, 255, 255, 0]);
    }

    #[test]
    fn sixteen_colours_still_have_two_indices_to_a_byte() {
        // Colour n has the red value n. The first index byte is 0x10: colour 0, then colour 1.
        let mut data = std::vec![2, 0, 16, 0];
        data.extend((0..16u16).flat_map(|n| (n << 11 | 1).to_le_bytes()));
        data.extend((0..32).map(|i| if i == 0 { 0x10 } else { 0x22 }));
        let size = data.len() as u32;
        data.extend(footer(8, 8, 7, size));
        let image = data.as_bclim().unwrap().to_rgba8().unwrap();
        assert_eq!([image[0], image[4], image[8]], [0, 8, 16]);
        assert_eq!(image[12 + 3], 255);
    }

    #[test]
    fn seventeen_colours_have_one_index_to_a_byte() {
        let mut data = std::vec![2, 0, 17, 0];
        data.extend((0..17u16).flat_map(|n| (n << 11 | 1).to_le_bytes()));
        let mut indices = std::vec![1; 64];
        indices[0] = 16;
        data.extend(indices);
        let size = data.len() as u32;
        data.extend(footer(8, 8, 7, size));
        let image = data.as_bclim().unwrap().to_rgba8().unwrap();
        assert_eq!([image[0], image[4]], [132, 8]);
    }

    #[test]
    fn tall_palette_images_are_not_read() {
        let mut data = std::vec![2, 0, 1, 0, 0xFE, 0xFF];
        data.extend(std::vec![0; 1024]);
        let size = data.len() as u32;
        let mut wide = data.clone();
        wide.extend(footer(8, 8, 7, size));
        assert!(wide.as_bclim().unwrap().to_rgba8().is_ok());
        data.extend(footer(8, 16, 7, size));
        assert!(matches!(
            data.as_bclim().unwrap().to_rgba8(),
            Err(Error::Unsupported(_))
        ));
        // Taller than wide, though both pad to 32.
        let mut padded = std::vec![2, 0, 1, 0, 0xFE, 0xFF];
        padded.extend(std::vec![0; 1024]);
        let size = padded.len() as u32;
        padded.extend(footer(20, 30, 7, size));
        assert!(padded.as_bclim().unwrap().to_rgba8().is_err());
    }

    #[test]
    fn a_palette_index_outside_the_palette_is_an_error() {
        let mut data = std::vec![2, 0, 1, 0, 0xFE, 0xFF];
        data.extend(std::vec![1; 32]);
        let size = data.len() as u32;
        data.extend(footer(8, 8, 7, size));
        assert!(data.as_bclim().unwrap().to_rgba8().is_err());
    }

    #[test]
    fn what_is_not_a_bclim_is_refused() {
        let good = footer(8, 8, 0, 0);
        assert!(good.as_bclim().is_ok());
        let mut bad = good.clone();
        bad[0x20] = 14; // format
        assert!(matches!(bad.as_bclim(), Err(Error::Unsupported(_))));
        bad = good.clone();
        bad[4..6].copy_from_slice(&[0xFE, 0xFF]); // big-endian
        assert!(matches!(bad.as_bclim(), Err(Error::Unsupported(_))));
        bad = good.clone();
        bad[0x1C] = 0; // no width
        assert!(bad.as_bclim().is_err());
        bad = good.clone();
        bad[0x24] = 1; // more data than file
        assert!(bad.as_bclim().is_err());
        bad = good.clone();
        bad[0x21] = 4; // orientation
        assert!(bad.as_bclim().unwrap().to_rgba8().is_err());
    }
}
