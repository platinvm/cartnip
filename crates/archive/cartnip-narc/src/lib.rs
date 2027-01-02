//! NARC, the DS archive format.
//!
//! ```no_run
//! use cartnip_narc::NarcExt;
//!
//! let data = std::fs::read("sprites.narc").unwrap();
//! let narc = data.as_narc()?;
//! for file in narc.files() {
//!     let file: &[u8] = file?; // borrowed from `data`
//! }
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! Compared with ndspy 4.2.0, which wrote the test archives (`tools/make_fixtures.py`): every
//! file's bytes, the name tree with file ids, and the same for an archive without names. Damaged
//! and cut archives give errors. Not tried on real files.
#![no_std]

pub use cartnip_nitrofs::{Entry, Name, NameTable, Target};

use cartnip_core::{Bytes, Confidence, Error, Format, Probe, Result};
use cartnip_nitro::NitroFile;
use cartnip_nitrofs::Ranges;

/// A NARC archive.
#[derive(Debug, Clone, Copy)]
pub struct Narc<B> {
    ranges: Ranges<B>,
    names: B,
    data: B,
}

impl<B: Bytes> Format<B> for Narc<B> {
    fn parse(src: B) -> Result<Self> {
        let file = NitroFile::open(src, b"NARC")?;
        let fat = file.require_whole(b"BTAF")?;
        let count = fat.u16_at(0)?;
        let table = fat.slice(4, u64::from(count) * 8)?;
        Ok(Narc {
            ranges: Ranges::new(table),
            names: file.require_whole(b"BTNF")?,
            data: file.require_whole(b"GMIF")?,
        })
    }
}

impl<B: Bytes> Probe<B> for Narc<B> {
    fn probe(src: &B) -> Confidence {
        match Narc::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(Error::BadMagic { .. } | Error::OutOfBounds { .. }) => Confidence::No,
            Err(_) => Confidence::Maybe,
        }
    }
}

impl<B: Bytes> Narc<B> {
    /// Number of files.
    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    /// Whether the archive has no files.
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// A file by index.
    pub fn file(&self, index: usize) -> Result<B> {
        self.ranges.get(index, &self.data)
    }

    /// All files. A damaged entry gives an error without hiding the ones after it.
    pub fn files(&self) -> impl ExactSizeIterator<Item = Result<B>> + '_ {
        (0..self.len()).map(|i| self.file(i))
    }

    /// The directory tree. Many archives have none, in which case it lists no files.
    pub fn names(&self) -> Result<NameTable<B>> {
        NameTable::new(self.names.clone())
    }
}

/// Adds [`as_narc`](NarcExt::as_narc) to any bytes.
pub trait NarcExt: Bytes {
    /// Interprets these bytes as a NARC archive.
    #[allow(clippy::wrong_self_convention)]
    fn as_narc(self) -> Result<Narc<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> NarcExt for B {}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    fn narc() -> Vec<u8> {
        let mut n = b"NARC\xFE\xFF\x00\x01\x41\0\0\0\x10\0\x03\0".to_vec();
        n.extend(b"BTAF\x14\0\0\0\x01\0\0\0\0\0\0\0\x05\0\0\0");
        n.extend(b"BTNF\x10\0\0\0\x04\0\0\0\0\0\x01\0");
        n.extend(b"GMIF\x0D\0\0\0hello");
        n
    }

    #[test]
    fn files_are_borrowed() {
        let data = narc();
        let file = data.as_narc().unwrap().file(0).unwrap();
        assert_eq!(file, b"hello");
        assert_eq!(file.as_ptr(), data[data.len() - 5..].as_ptr());
    }

    #[test]
    fn unnamed_archives_list_no_names() {
        assert!(narc()
            .as_narc()
            .unwrap()
            .names()
            .unwrap()
            .files()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn bad_input() {
        let mut data = narc();
        assert!(data.as_narc().unwrap().file(1).is_err());
        data[0x20] = 99; // the file now ends outside the archive
        assert!(data.as_narc().unwrap().file(0).is_err());
        assert_eq!(Narc::probe(&&b"nope"[..]), Confidence::No);
    }
}
