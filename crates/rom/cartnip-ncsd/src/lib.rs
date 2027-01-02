//! NCSD, the 3DS cartridge image (`.3ds`, `.cci`): up to eight NCCH partitions.
//!
//! # What was checked, and what was not
//!
//! A synthetic image read back by pyctr 0.7.6 (media id, offset and size of each partition)
//! agrees with this crate, and every byte of it damaged and every length cut gives an error or a
//! result, never a panic. The media unit size is not read by pyctr and rests on the fixture script.
//! Read only, on a decrypted `.3ds` of Pokemon X (nothing is kept here): partitions 0, 1 and 7 are
//! found and are NCCHs, and the probe says `Certain`. Not checked: the card info and the signature,
//! and any second reader on the real file.
#![no_std]

use cartnip_core::{le, Bytes, Error, Format, Result};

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

    /// A partition, or `None` if the slot is empty. The slots are numbered 0 to 7 and a number
    /// outside them is an `Invalid` error, as for every other list index in these crates.
    ///
    /// 0 is the game, 1 the manual, 2 the download play child, 6 and 7 system updates.
    pub fn partition(&self, index: usize) -> Result<Option<B>> {
        if index >= 8 {
            return Err(Error::Invalid("no such partition"));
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
        cartnip_core::Confidence::from_magic(src, 0x100, b"NCSD", || {
            let Ok(ncsd) = Ncsd::parse(src.clone()) else {
                return false;
            };
            // The signature alone is four bytes; a program in the first partition makes it certain.
            matches!(ncsd.partition(0), Ok(Some(game)) if game.expect_magic(0x100, b"NCCH").is_ok())
        })
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_ncsd`](NcsdExt::as_ncsd) to any bytes.
    pub trait NcsdExt {
        /// Interprets these bytes as a cartridge image.
        fn as_ncsd -> Ncsd;
    }
}
