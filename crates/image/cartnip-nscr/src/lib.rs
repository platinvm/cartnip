//! NSCR, the DS screen file: a tile map.
//!
//! Usually compressed inside a ROM; decompress it first.
//!
//! The entries were compared with ndspy 4.2.0, but ndspy cannot read NSCR files, so what the
//! header fields mean (size in pixels, the format field that makes entries one byte) was checked
//! against files written by our own fixture script only, and one-byte entries have no reference.
//! Damaged and cut files give errors. Read only, all 3,260 NSCRs of the ROMs of Pokemon Black,
//! HeartGold and Platinum parse (none are kept here); what they show was not compared with a
//! second reader. The screen format with 256
//! colours and 16-bit entries is read like the 16-colour one.
#![no_std]

use cartnip_core::{le, Bytes, Format, Result};
use cartnip_nitro::NitroFile;
pub use cartnip_tiles::MapEntry;

/// A screen built from tiles (`.NSCR`).
#[derive(Debug, Clone, Copy)]
pub struct Nscr<B> {
    data: B,
    width: u16,
    height: u16,
    affine: bool,
}

impl<B: Bytes> Format<B> for Nscr<B> {
    fn parse(src: B) -> Result<Self> {
        let part = NitroFile::open(src, b"RCSN")?.require_section(b"NRCS")?;
        let head: [u8; 12] = part.data.array_at(0)?;
        Ok(Nscr {
            data: part.payload(12, le::u32(&head, 8).into())?,
            width: le::u16(&head, 0),
            height: le::u16(&head, 2),
            affine: le::u16(&head, 6) == 1,
        })
    }
}

impl<B: Bytes> Nscr<B> {
    /// Width in pixels.
    pub fn width(&self) -> u16 {
        self.width
    }

    /// Height in pixels.
    pub fn height(&self) -> u16 {
        self.height
    }

    /// Whether entries are only a tile number, without flips or a palette.
    pub fn is_affine(&self) -> bool {
        self.affine
    }

    fn entry_size(&self) -> u64 {
        if self.affine {
            1
        } else {
            2
        }
    }

    /// Number of map entries.
    pub fn len(&self) -> usize {
        (self.data.size() / self.entry_size()) as usize
    }

    /// Whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// One entry, in stored order.
    pub fn get(&self, index: usize) -> Result<MapEntry> {
        if self.affine {
            return self
                .data
                .u8_at(index as u64)
                .map(|tile| MapEntry(tile.into()));
        }
        self.data
            .u16_at((index as u64).saturating_mul(2))
            .map(MapEntry)
    }
}

impl<B: Bytes> cartnip_core::Probe<B> for Nscr<B> {
    fn probe(src: &B) -> cartnip_core::Confidence {
        use cartnip_core::Confidence;
        match Nscr::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(cartnip_core::Error::BadMagic { .. } | cartnip_core::Error::OutOfBounds { .. }) => {
                Confidence::No
            }
            Err(_) => Confidence::Maybe,
        }
    }
}

/// Adds [`as_nscr`](NscrExt::as_nscr) to any bytes.
pub trait NscrExt: Bytes {
    /// Interprets these bytes as a screen.
    #[allow(clippy::wrong_self_convention)]
    fn as_nscr(self) -> Result<Nscr<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> NscrExt for B {}
