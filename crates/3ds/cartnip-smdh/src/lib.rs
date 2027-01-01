//! SMDH, the titles, settings and icons of a 3DS program, as the HOME Menu shows them. Usually
//! the file `icon` in an ExeFS, or a `.smdh` next to homebrew.
//!
//! Icons are taken to be RGB565, as in every known file; the format does not say. Channels are
//! widened to 8 bits by repeating their top bits, so they can differ by one from tools that round
//! down after multiplying.
//!
//! Compared with pyctr 0.7.6, which read back the file written by `tools/make_fixtures.py`:
//! titles, region lockout, flags and both icons. It does not read the version, the age ratings,
//! the EULA version or the StreetPass id, so those are checked against the fixture script only.
//! Not tried on real files.
#![no_std]

extern crate alloc;

use alloc::{string::String, vec::Vec};
use cartnip_core::{le, Bytes, Confidence, Format, Probe, Result};

/// Length of every SMDH.
pub const SIZE: u64 = 0x36C0;

/// An SMDH.
#[derive(Debug, Clone, Copy)]
pub struct Smdh<B> {
    src: B,
    settings: [u8; 0x30],
    version: u16,
}

/// A language that has its own titles. The format has room for four more, which are unused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum Language {
    Japanese,
    English,
    French,
    German,
    Italian,
    Spanish,
    SimplifiedChinese,
    Korean,
    Dutch,
    Portuguese,
    Russian,
    TraditionalChinese,
}

/// The names of a program in one language. All three can be empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    /// The short description: the name of the program.
    pub short: String,
    /// The long description.
    pub long: String,
    /// Who published it.
    pub publisher: String,
}

impl<B: Bytes> Format<B> for Smdh<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"SMDH")?;
        let src = src.slice(0, SIZE)?;
        Ok(Smdh {
            version: src.u16_at(4)?,
            settings: src.array_at(0x2008)?,
            src,
        })
    }
}

impl<B: Bytes> Probe<B> for Smdh<B> {
    fn probe(src: &B) -> Confidence {
        match Smdh::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(_) => Confidence::No,
        }
    }
}

/// Text that ends at the first zero unit. Units that are not UTF-16 become U+FFFD.
fn text(raw: &[u8]) -> String {
    let units = raw
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|&unit| unit != 0);
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

impl<B: Bytes> Smdh<B> {
    /// The version of the format.
    pub fn version(&self) -> u16 {
        self.version
    }

    /// The titles in one language.
    pub fn title(&self, language: Language) -> Result<Title> {
        let raw: [u8; 0x200] = self.src.array_at(8 + 0x200 * language as u64)?;
        Ok(Title {
            short: text(&raw[..0x80]),
            long: text(&raw[0x80..0x180]),
            publisher: text(&raw[0x180..]),
        })
    }

    /// The age rating byte of each rating board, as stored. See 3dbrew for their order and bits.
    pub fn age_ratings(&self) -> [u8; 16] {
        le::array(&self.settings, 0)
    }

    /// The regions that may run the program, one bit each from Japan in bit 0. Region free
    /// programs have `0x7FFF_FFFF`.
    pub fn region_lockout(&self) -> u32 {
        le::u32(&self.settings, 0x10)
    }

    /// The flags, as stored: bit 0 is "visible in the HOME Menu", and so on.
    pub fn flags(&self) -> u32 {
        le::u32(&self.settings, 0x20)
    }

    /// The version of the licence agreement that has to be accepted, as `(major, minor)`.
    pub fn eula_version(&self) -> (u8, u8) {
        (self.settings[0x25], self.settings[0x24])
    }

    /// The id used for StreetPass.
    pub fn streetpass_id(&self) -> u32 {
        le::u32(&self.settings, 0x2C)
    }

    /// The 24x24 icon, row by row from the top, as red, green and blue.
    pub fn small_icon(&self) -> Result<Vec<[u8; 3]>> {
        self.icon(0x2040, 24)
    }

    /// The 48x48 icon, row by row from the top, as red, green and blue.
    pub fn large_icon(&self) -> Result<Vec<[u8; 3]>> {
        self.icon(0x24C0, 48)
    }

    fn icon(&self, at: u64, side: usize) -> Result<Vec<[u8; 3]>> {
        let raw = self.src.bytes_at(at, (side * side * 2) as u64)?;
        let pixel = |i: usize| {
            let (x, y) = (i % side, i / side);
            // Tiles of 8x8 run row by row; inside one, the bits of x and y alternate.
            let inside = (0..3).fold(0, |n, bit| {
                n | (x >> bit & 1) << (2 * bit) | (y >> bit & 1) << (2 * bit + 1)
            });
            let at = 2 * (((y / 8) * (side / 8) + x / 8) * 64 + inside);
            rgb8(u16::from_le_bytes([raw[at], raw[at + 1]]))
        };
        Ok((0..side * side).map(pixel).collect())
    }
}

/// Widens an RGB565 colour, red in the top bits.
fn rgb8(color: u16) -> [u8; 3] {
    let (r, g, b) = (color >> 11, color >> 5 & 0x3F, color & 0x1F);
    [
        (r << 3 | r >> 2) as u8,
        (g << 2 | g >> 4) as u8,
        (b << 3 | b >> 2) as u8,
    ]
}

/// Adds [`as_smdh`](SmdhExt::as_smdh) to any bytes.
pub trait SmdhExt: Bytes {
    /// Interprets these bytes as an SMDH.
    #[allow(clippy::wrong_self_convention)]
    fn as_smdh(self) -> Result<Smdh<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> SmdhExt for B {}
