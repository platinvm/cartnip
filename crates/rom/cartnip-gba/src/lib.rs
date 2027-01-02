//! Game Boy Advance ROMs.
//!
//! A GBA ROM is a header followed by whatever the game wants: there is no file system. Besides
//! the [`Header`], this crate offers the two things that hold for most games: following
//! [pointers](Gba::resolve) and [finding compressed data](Gba::find_compressed).
//!
//! ```no_run
//! use cartnip_gba::GbaExt;
//!
//! let rom = std::fs::read("game.gba").unwrap();
//! let gba = rom.as_gba()?;
//! println!("{}", gba.header().title().escape_ascii());
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! Compared with gbafix and mGBA. Smoke-tested, read only, on three real dumps (Pokemon Emerald,
//! Fire Red and Sapphire): the header parses and [`Gba::find_compressed`] finishes in a few tens
//! of milliseconds, finding thousands of blocks. What it found was not compared with anything, and
//! no game data is kept in the repository. Only the fixed byte 0x96 is needed
//! to parse a header (the checksum is checked by [`Probe`] only), and the logo is neither read nor
//! checked. Scanning for compressed data reads every aligned word, and for each candidate decodes
//! up to 256 KiB. The time is not bounded for a ROM made to be slow (not tried), but the memory
//! is. Save files, multiboot images and the BIOS are not handled.
#![no_std]

use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};
use cartnip_cx::{measure, Info};

/// Where the cartridge appears in the GBA's address space.
pub const ROM_BASE: u32 = 0x0800_0000;
/// Largest cartridge the address space has room for.
pub const MAX_SIZE: u64 = 32 << 20;

const HEADER_SIZE: usize = 0xC0;

/// The first 192 bytes of a ROM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    raw: [u8; HEADER_SIZE],
}

impl Header {
    /// The title, without its zero padding.
    pub fn title(&self) -> &[u8] {
        trim(&self.raw[0xA0..0xAC])
    }
    /// The four-character game code. The last character is the region.
    pub fn game_code(&self) -> [u8; 4] {
        le::array(&self.raw, 0xAC)
    }
    /// The two-character publisher code.
    pub fn maker_code(&self) -> [u8; 2] {
        le::array(&self.raw, 0xB0)
    }
    /// Revision, starting at 0.
    pub fn version(&self) -> u8 {
        self.raw[0xBC]
    }
    /// The checksum stored in the header.
    pub fn checksum(&self) -> u8 {
        self.raw[0xBD]
    }
    /// The checksum the header should have. The console refuses to boot if they differ.
    pub fn expected_checksum(&self) -> u8 {
        self.raw[0xA0..0xBD]
            .iter()
            .fold(0u8, |sum, b| sum.wrapping_sub(*b))
            .wrapping_sub(0x19)
    }
    /// The header's bytes.
    pub fn as_bytes(&self) -> &[u8; HEADER_SIZE] {
        &self.raw
    }
}

fn trim(text: &[u8]) -> &[u8] {
    &text[..text.iter().position(|&b| b == 0).unwrap_or(text.len())]
}

/// A GBA ROM.
#[derive(Debug, Clone, Copy)]
pub struct Gba<B> {
    src: B,
    header: Header,
}

impl<B: Bytes> Format<B> for Gba<B> {
    fn parse(src: B) -> Result<Self> {
        let header = Header {
            raw: src.array_at(0)?,
        };
        if header.raw[0xB2] != 0x96 {
            return Err(Error::Invalid("GBA header has no fixed value 0x96"));
        }
        Ok(Gba { src, header })
    }
}

impl<B: Bytes> Probe<B> for Gba<B> {
    fn probe(src: &B) -> Confidence {
        match Gba::parse(src.clone()) {
            Ok(gba) if gba.header.checksum() == gba.header.expected_checksum() => {
                Confidence::Certain
            }
            _ => Confidence::No,
        }
    }
}

impl<B: Bytes> Gba<B> {
    /// The header.
    pub fn header(&self) -> &Header {
        &self.header
    }

    /// Everything from the address `pointer` to the end of the ROM.
    ///
    /// All three mirrors of the cartridge are accepted. The end of the data is not known, so
    /// give the result to something that can tell, such as a decompressor.
    pub fn resolve(&self, pointer: u32) -> Result<B> {
        match self.offset_of(pointer) {
            Some(offset) => self.src.slice_from(offset),
            None => Err(Error::Invalid("pointer does not lead into the ROM")),
        }
    }

    fn offset_of(&self, pointer: u32) -> Option<u64> {
        let offset = u64::from(pointer & 0x01FF_FFFF);
        (matches!(pointer >> 24, 0x08..=0x0D) && offset < self.src.size()).then_some(offset)
    }

    /// Reads the pointer stored at `offset` and resolves it.
    pub fn follow(&self, offset: u64) -> Result<B> {
        self.resolve(self.src.u32_at(offset)?)
    }

    /// Finds every aligned word that could be a pointer into the ROM. Expect false positives.
    ///
    /// Reads the ROM into memory if it is not there yet.
    pub fn find_pointers(&self) -> Result<impl Iterator<Item = (u64, u32)> + '_> {
        let data = self.src.read_all()?;
        Ok((0..data.len() / 4).filter_map(move |i| {
            let word = le::u32(&data, i * 4);
            self.offset_of(word).map(|_| (i as u64 * 4, word))
        }))
    }

    /// Finds aligned blocks that decompress to at least `min_size` bytes, as offset and details.
    ///
    /// Every candidate is checked by decoding it to the end, without allocating. Random data
    /// can still pass: raise `min_size` to see fewer false positives. Scanning resumes after
    /// each block found. Reads the ROM into memory if it is not there yet.
    pub fn find_compressed(
        &self,
        min_size: usize,
    ) -> Result<impl Iterator<Item = (u64, Info)> + '_> {
        let data = self.src.read_all()?;
        let mut pos = HEADER_SIZE;
        Ok(core::iter::from_fn(move || {
            while let Some(rest) = data.get(pos..).filter(|rest| rest.len() >= 4) {
                let at = pos;
                pos += 4;
                // LZ11 is not in the GBA BIOS.
                if !matches!(rest[0], 0x10 | 0x24 | 0x28 | 0x30) {
                    continue;
                }
                let size = (le::u32(rest, 0) >> 8) as usize;
                // Nothing larger than work RAM can be decompressed in one piece.
                if size < min_size.max(1) || size > 256 << 10 {
                    continue;
                }
                if let Ok(info) = measure(rest) {
                    pos = (at + info.compressed_size).next_multiple_of(4);
                    return Some((at as u64, info));
                }
            }
            None
        }))
    }

    /// The whole ROM as bytes.
    pub fn into_inner(self) -> B {
        self.src
    }
}

/// Adds [`as_gba`](GbaExt::as_gba) to any bytes.
pub trait GbaExt: Bytes {
    /// Interprets these bytes as a GBA ROM.
    #[allow(clippy::wrong_self_convention)]
    fn as_gba(self) -> Result<Gba<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> GbaExt for B {}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{vec, vec::Vec};

    fn rom() -> Vec<u8> {
        let mut rom = vec![0; 0x200];
        rom[0xA0..0xA4].copy_from_slice(b"TEST");
        rom[0xAC..0xB2].copy_from_slice(b"ABCE01");
        rom[0xB2] = 0x96;
        let sum = Header {
            raw: le::array(&rom, 0),
        }
        .expected_checksum();
        rom[0xBD] = sum;
        rom[0xC0..0xC4].copy_from_slice(&(ROM_BASE + 0x100).to_le_bytes());
        rom[0x100..0x106].copy_from_slice(&[0x30, 40, 0, 0, 0xA5, 7]);
        rom
    }

    #[test]
    fn header_and_probe() {
        let mut rom = rom();
        let gba = rom.as_gba().unwrap();
        assert_eq!(gba.header().title(), b"TEST");
        assert_eq!(&gba.header().game_code(), b"ABCE");
        assert_eq!(Gba::probe(&&rom[..]), Confidence::Certain);
        rom[0xA0] ^= 1;
        assert_eq!(Gba::probe(&&rom[..]), Confidence::No);
    }

    #[test]
    fn pointers_lead_to_compressed_data() {
        let rom = rom();
        let gba = rom.as_gba().unwrap();
        assert_eq!(
            gba.find_pointers().unwrap().collect::<Vec<_>>(),
            [(0xC0, 0x0800_0100)]
        );
        assert_eq!(gba.follow(0xC0).unwrap().as_ptr(), rom[0x100..].as_ptr());
        let (at, info) = gba.find_compressed(16).unwrap().next().unwrap();
        assert_eq!(
            (at, info.compressed_size, info.decompressed_size),
            (0x100, 6, 40)
        );
        assert!(gba.resolve(0x0300_0000).is_err());
        assert!(gba.resolve(0x0800_0200).is_err());
    }
}
