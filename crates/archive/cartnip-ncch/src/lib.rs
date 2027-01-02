//! NCCH, one 3DS program or data archive (`.cxi`, `.cfa`).
//!
//! Nothing here decrypts. Retail dumps must be decrypted first; [`Ncch::is_marked_encrypted`]
//! tells you what the header claims.
//!
//! # What was checked, and what was not
//!
//! Synthetic files read back by pyctr 0.7.6 (product code, program id, the encryption mark, and
//! the offset and size of each section) agree with this crate, and every byte of them damaged and
//! every length cut gives an error or a result, never a panic. The media unit size and the flag
//! for compressed code are not read by pyctr and rest on the fixture script. Read only, on a
//! decrypted `.3ds` of Pokemon X (nothing is kept here): the three partitions are NCCHs, and for the
//! game the extended header, the ExeFS (with `.code`, `icon` and `banner`) and a RomFS of 653 files
//! can be read, and `.code` decompresses with `cartnip-blz`. Not checked: encrypted files (nothing
//! is decrypted), the signature and hashes, and any second reader on the real file.
#![no_std]

use cartnip_core::{le, Bytes, Format, Result};

/// The smallest unit that sizes and offsets in the header count: 0x200 bytes.
///
/// The unit in use is this shifted left by the media unit size exponent, which is byte 6 of the
/// flags at 0x188 (0 for most files, larger for big images). Exponents above 16 are read as 16.
/// Sections and partitions are returned as bytes, the unit is already applied.
pub const MEDIA_UNIT: u64 = 0x200;

/// One program or data archive (`.cxi`, `.cfa`).
#[derive(Debug, Clone, Copy)]
pub struct Ncch<B> {
    src: B,
    head: [u8; 0x200],
}

impl<B: Bytes> Format<B> for Ncch<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0x100, b"NCCH")?;
        Ok(Ncch {
            head: src.array_at(0)?,
            src,
        })
    }
}

impl<B: Bytes> Ncch<B> {
    /// The id of the program.
    pub fn program_id(&self) -> u64 {
        le::u64(&self.head, 0x118)
    }

    /// The product code, such as `CTR-P-XXXX`.
    pub fn product_code(&self) -> &[u8] {
        cartnip_core::trim_zero(&self.head[0x150..0x160])
    }

    /// The two-character publisher code.
    pub fn maker_code(&self) -> [u8; 2] {
        le::array(&self.head, 0x110)
    }

    /// Whether the header says the contents are encrypted.
    ///
    /// Some tools decrypt the contents without updating the header, so this does not stop you
    /// from opening the sections. If they really are encrypted, parsing them will fail.
    pub fn is_marked_encrypted(&self) -> bool {
        self.head[0x18F] & 4 == 0
    }

    fn section(&self, at: usize) -> Result<Option<B>> {
        let (offset, len) = (le::u32(&self.head, at), le::u32(&self.head, at + 4));
        if len == 0 {
            return Ok(None);
        }
        let unit = MEDIA_UNIT << self.head[0x188 + 6].min(16);
        self.src
            .slice(u64::from(offset) * unit, u64::from(len) * unit)
            .map(Some)
    }

    /// The extended header, which describes how to run the program.
    pub fn extended_header(&self) -> Result<Option<B>> {
        match le::u32(&self.head, 0x180) {
            0 => Ok(None),
            len => self.src.slice(0x200, len.into()).map(Some),
        }
    }

    /// Unencrypted text, usually a list of SDK libraries.
    pub fn plain_region(&self) -> Result<Option<B>> {
        self.section(0x190)
    }

    /// The boot logo, if stored outside the ExeFS.
    pub fn logo(&self) -> Result<Option<B>> {
        self.section(0x198)
    }

    /// Code, icon and banner. Open with `cartnip-exefs`.
    pub fn exefs(&self) -> Result<Option<B>> {
        self.section(0x1A0)
    }

    /// The game's files. Open with `cartnip-ctr-romfs`.
    pub fn romfs(&self) -> Result<Option<B>> {
        self.section(0x1B0)
    }

    /// Whether the code in the ExeFS is compressed (backwards LZ).
    ///
    /// The flag lives in the extended header. An NCCH without one is a data archive (such as a
    /// manual) and has no code, so it is not compressed: this returns `Ok(false)`.
    pub fn is_code_compressed(&self) -> Result<bool> {
        let Some(header) = self.extended_header()? else {
            return Ok(false);
        };
        Ok(header.u8_at(0xD)? & 1 != 0)
    }
}

impl<B: Bytes> cartnip_core::Probe<B> for Ncch<B> {
    fn probe(src: &B) -> cartnip_core::Confidence {
        cartnip_core::Confidence::from_magic(src, 0x100, b"NCCH", || {
            let Ok(ncch) = Ncch::parse(src.clone()) else {
                return false;
            };
            // The signature alone is four bytes; sections that fit and exist make it certain.
            let sections = [ncch.extended_header(), ncch.exefs(), ncch.romfs()];
            let fit = sections.iter().all(|section| section.is_ok());
            let any = sections
                .iter()
                .any(|section| matches!(section, Ok(Some(_))));
            fit && any
        })
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_ncch`](NcchExt::as_ncch) to any bytes.
    pub trait NcchExt {
        /// Interprets these bytes as an NCCH.
        fn as_ncch -> Ncch;
    }
}
