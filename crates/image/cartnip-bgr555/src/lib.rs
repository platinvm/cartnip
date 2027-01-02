//! BGR555, the 15-bit colour format of the GBA and DS, and palettes made of it.
//!
//! ```
//! use cartnip_bgr555::Palette;
//!
//! let palette = Palette::new(&[0x1F, 0x00, 0xFF, 0x7F][..]);
//! assert_eq!(palette.get(0)?.to_rgb8(), [255, 0, 0]);
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! Every 15-bit value is a colour, so there is nothing to reject in a palette except an index
//! past its end. Bit 15 is ignored, and the alpha of 3D textures is not handled. Compared with
//! ndspy, but not tried on real files.
#![no_std]

use cartnip_core::{Bytes, Result};

/// A 15-bit colour: 5 bits each of red (lowest), green and blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Bgr555(pub u16);

impl Bgr555 {
    /// Expands to 8 bits per channel, mapping 31 to 255.
    #[inline]
    #[must_use]
    pub const fn to_rgb8(self) -> [u8; 3] {
        [widen(self.0), widen(self.0 >> 5), widen(self.0 >> 10)]
    }
}

#[inline]
const fn widen(five: u16) -> u8 {
    let v = (five & 31) as u8;
    v << 3 | v >> 2
}

impl From<Bgr555> for [u8; 3] {
    fn from(color: Bgr555) -> Self {
        color.to_rgb8()
    }
}

/// A list of [`Bgr555`] colours.
#[derive(Debug, Clone, Copy)]
pub struct Palette<B> {
    data: B,
}

impl<B: Bytes> Palette<B> {
    /// Views bytes as colours. A trailing odd byte is ignored.
    pub fn new(data: B) -> Self {
        Palette { data }
    }

    /// Number of colours.
    pub fn len(&self) -> usize {
        (self.data.size() / 2) as usize
    }

    /// Whether there are no colours.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// One colour.
    pub fn get(&self, index: usize) -> Result<Bgr555> {
        self.data
            .u16_at((index as u64).saturating_mul(2))
            .map(Bgr555)
    }

    /// All colours. Data in memory is borrowed.
    pub fn colors(&self) -> Result<impl ExactSizeIterator<Item = Bgr555> + '_> {
        let data = self.data.read_all()?;
        Ok((0..data.len() / 2)
            .map(move |i| Bgr555(u16::from_le_bytes([data[i * 2], data[i * 2 + 1]]))))
    }

    /// The underlying bytes.
    pub fn into_inner(self) -> B {
        self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_expand_to_full_range() {
        assert_eq!(Bgr555(0x7FFF).to_rgb8(), [255; 3]);
        assert_eq!(Bgr555(0x001F).to_rgb8(), [255, 0, 0]);
        assert_eq!(Bgr555(0x7C00).to_rgb8(), [0, 0, 255]);
    }

    #[test]
    fn huge_index_is_an_error() {
        let palette = Palette::new(&[0x1F, 0][..]);
        assert_eq!(palette.get(0), Ok(Bgr555(0x1F)));
        assert!(palette.get(1 << (usize::BITS - 1)).is_err());
        assert!(palette.get(usize::MAX).is_err());
    }
}
