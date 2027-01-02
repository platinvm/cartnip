//! NCCH, one 3DS program or data archive (`.cxi`, `.cfa`).
//!
//! Nothing here decrypts. Retail dumps must be decrypted first; [`Ncch::is_marked_encrypted`]
//! tells you what the header claims.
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
        let code = &self.head[0x150..0x160];
        &code[..code.iter().position(|&b| b == 0).unwrap_or(16)]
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
        use cartnip_core::Confidence;
        let Ok(ncch) = Ncch::parse(src.clone()) else {
            return Confidence::No;
        };
        // The signature alone is four bytes; sections that fit make it certain.
        let sections = [ncch.extended_header(), ncch.exefs(), ncch.romfs()];
        let fit = sections.iter().all(|section| section.is_ok());
        let any = sections
            .iter()
            .any(|section| matches!(section, Ok(Some(_))));
        if fit && any {
            Confidence::Certain
        } else {
            Confidence::Likely
        }
    }
}

/// Adds [`as_ncch`](NcchExt::as_ncch) to any bytes.
pub trait NcchExt: Bytes {
    /// Interprets these bytes as an NCCH.
    #[allow(clippy::wrong_self_convention)]
    fn as_ncch(self) -> Result<Ncch<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> NcchExt for B {}
