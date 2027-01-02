//! NCSD, the 3DS cartridge image (`.3ds`, `.cci`): up to eight NCCH partitions.
#![no_std]

use cartnip_core::{le, Bytes, Format, Result};

/// The smallest unit that sizes and offsets in the header count: 0x200 bytes.
///
/// The unit in use is this shifted left by the media unit size exponent, which is byte 6 of the
/// flags at 0x188 (0 for most files, larger for big images). Exponents above 16 are read as 16.
/// Sections and partitions are returned as bytes, the unit is already applied.
pub const MEDIA_UNIT: u64 = 0x200;

/// A cartridge dump (`.3ds`, `.cci`).
#[derive(Debug, Clone, Copy)]
pub struct Ncsd<B> {
    src: B,
    head: [u8; 0x200],
}

impl<B: Bytes> Format<B> for Ncsd<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0x100, b"NCSD")?;
        Ok(Ncsd {
            head: src.array_at(0)?,
            src,
        })
    }
}

impl<B: Bytes> Ncsd<B> {
    /// The media id, which matches the main program's title id.
    pub fn media_id(&self) -> u64 {
        le::u64(&self.head, 0x108)
    }

    /// A partition, or `None` if the slot is empty.
    ///
    /// 0 is the game, 1 the manual, 2 the download play child, 6 and 7 system updates.
    pub fn partition(&self, index: usize) -> Result<Option<B>> {
        if index >= 8 {
            return Ok(None);
        }
        let at = 0x120 + index * 8;
        let (offset, len) = (le::u32(&self.head, at), le::u32(&self.head, at + 4));
        if len == 0 {
            return Ok(None);
        }
        // The unit can be enlarged for big cartridges.
        let unit = MEDIA_UNIT << self.head[0x188 + 6].min(16);
        self.src
            .slice(u64::from(offset) * unit, u64::from(len) * unit)
            .map(Some)
    }
}

impl<B: Bytes> cartnip_core::Probe<B> for Ncsd<B> {
    fn probe(src: &B) -> cartnip_core::Confidence {
        use cartnip_core::Confidence;
        let Ok(ncsd) = Ncsd::parse(src.clone()) else {
            return Confidence::No;
        };
        // The signature alone is four bytes; a program in the first partition makes it certain.
        match ncsd.partition(0) {
            Ok(Some(game)) if game.expect_magic(0x100, b"NCCH").is_ok() => Confidence::Certain,
            _ => Confidence::Likely,
        }
    }
}

/// Adds [`as_ncsd`](NcsdExt::as_ncsd) to any bytes.
pub trait NcsdExt: Bytes {
    /// Interprets these bytes as a cartridge image.
    #[allow(clippy::wrong_self_convention)]
    fn as_ncsd(self) -> Result<Ncsd<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> NcsdExt for B {}
