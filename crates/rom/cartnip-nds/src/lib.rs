//! Nintendo DS ROMs.
//!
//! Files come out as plain bytes. This crate does not know what is inside them: pass them to
//! another format crate if you care.
//!
//! Reading a file from disk needs `cartnip_core::open_file`, which exists only with the `std`
//! feature of this crate (it turns on that of `cartnip-core`). Without it, pass bytes.
//!
//! ```no_run
//! use cartnip_core::{open_file, Bytes};
//! use cartnip_nds::NdsExt;
//!
//! let rom = open_file("game.nds")?.as_nds()?; // reads only the header
//! for (path, id) in rom.names()?.files()? {
//!     println!("{path}: {} bytes", cartnip_core::Source::size(&rom.file(id)?));
//! }
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! Compared with ndspy 4.2.0, which wrote the test ROM (`tools/make_fixtures.py`): header fields,
//! the header checksum, every file, both programs, the overlay table and the name tree. The banner
//! was checked against what the fixture script wrote, because ndspy has no banner reader. Damaged
//! and cut ROMs give errors. Not tried on real files, and not on ROMs with a DSi header or a
//! banner of version 0x103 beyond its first 0xA40 bytes. ndspy's banner sizes for versions 3 and
//! 0x103 (0x1240 and 0x23C0) differ from the 0xA40 this crate reads: it reads only that prefix.
#![no_std]

mod banner;
mod header;

pub use banner::{Banner, Language};
pub use cartnip_nitrofs::{Entry, Name, NameTable, Target};
pub use header::Header;

use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};
use cartnip_nitrofs::Ranges;

/// Which of the two processors something runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cpu {
    /// The main processor.
    Arm9,
    /// The secondary processor, used for sound and input.
    Arm7,
}

/// A DS ROM.
#[derive(Debug, Clone, Copy)]
pub struct Nds<B> {
    src: B,
    header: Header,
    fat: Ranges<B>,
}

impl<B: Bytes> Format<B> for Nds<B> {
    fn parse(src: B) -> Result<Self> {
        let header = Header::new(src.array_at(0)?);
        if header.header_size() < 0x200 {
            return Err(Error::Invalid("DS header size"));
        }
        let (at, len) = header.fat();
        let fat = Ranges::new(src.slice(at.into(), len.into())?);
        Ok(Nds { src, header, fat })
    }
}

impl<B: Bytes> Probe<B> for Nds<B> {
    fn probe(src: &B) -> Confidence {
        match Nds::parse(src.clone()) {
            Ok(rom) if rom.header.checksum() == rom.header.expected_checksum() => {
                Confidence::Certain
            }
            _ => Confidence::No,
        }
    }
}

impl<B: Bytes> Nds<B> {
    /// The header.
    pub fn header(&self) -> &Header {
        &self.header
    }

    /// Number of files, including overlays and files without a name.
    pub fn file_count(&self) -> usize {
        self.fat.len()
    }

    /// A file by id.
    pub fn file(&self, id: u16) -> Result<B> {
        self.fat.get(id.into(), &self.src)
    }

    /// A file by path, such as `"data/icon.narc"`. Case matters.
    pub fn file_by_path(&self, path: &str) -> Result<Option<B>> {
        match self.names()?.find(path)? {
            Some(Target::File(id)) => self.file(id).map(Some),
            _ => Ok(None),
        }
    }

    /// The directory tree.
    pub fn names(&self) -> Result<NameTable<B>> {
        let (at, len) = self.header.fnt();
        NameTable::new(self.src.slice(at.into(), len.into())?)
    }

    /// A processor's main program as stored. The ARM9 one is often compressed (backwards LZ).
    pub fn program(&self, cpu: Cpu) -> Result<B> {
        let (at, len) = self.header.program(cpu);
        self.src.slice(at.into(), len.into())
    }

    /// A processor's overlays.
    pub fn overlays(&self, cpu: Cpu) -> Result<impl Iterator<Item = Result<Overlay>>> {
        let (at, len) = self.header.overlays(cpu);
        let table = self.src.slice(at.into(), len.into())?;
        Ok((0..u64::from(len / 32)).map(move |i| table.array_at(i * 32).map(Overlay::new)))
    }

    /// The icon and titles shown in the console's menu, if there are any.
    pub fn banner(&self) -> Result<Option<Banner<B>>> {
        match self.header.banner_offset() {
            0 => Ok(None),
            at => Banner::parse(self.src.slice_from(at.into())?).map(Some),
        }
    }

    /// The whole ROM as bytes.
    pub fn into_inner(self) -> B {
        self.src
    }
}

/// Code that is loaded into memory when needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Overlay {
    /// Overlay number.
    pub id: u32,
    /// Where it is loaded.
    pub ram_address: u32,
    /// Size once loaded.
    pub ram_size: u32,
    /// Size of the zero-initialised memory after it.
    pub bss_size: u32,
    /// The file holding it.
    pub file_id: u16,
    /// Whether the file is compressed (backwards LZ).
    pub compressed: bool,
}

impl Overlay {
    fn new(raw: [u8; 32]) -> Self {
        Overlay {
            id: le::u32(&raw, 0),
            ram_address: le::u32(&raw, 4),
            ram_size: le::u32(&raw, 8),
            bss_size: le::u32(&raw, 12),
            file_id: le::u16(&raw, 24),
            compressed: raw[31] & 1 != 0,
        }
    }
}

/// Adds [`as_nds`](NdsExt::as_nds) to any bytes.
pub trait NdsExt: Bytes {
    /// Interprets these bytes as a DS ROM.
    #[allow(clippy::wrong_self_convention)]
    fn as_nds(self) -> Result<Nds<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> NdsExt for B {}

/// CRC-16 as the DS BIOS computes it.
pub fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0xFFFF, |crc, &byte| {
        (0..8).fold(crc ^ u16::from(byte), |crc, _| {
            crc >> 1 ^ if crc & 1 != 0 { 0xA001 } else { 0 }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_check_value() {
        // The standard check value for CRC-16/MODBUS.
        assert_eq!(crc16(b"123456789"), 0x4B37);
    }

    #[test]
    fn junk_is_rejected() {
        assert!([0u8; 0x200].as_nds().is_err());
        assert!([0u8; 0x1FF].as_nds().is_err());
        assert_eq!(Nds::probe(&&[0xFFu8; 0x400][..]), Confidence::No);
    }
}
