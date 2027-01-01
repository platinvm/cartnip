//! ExeFS, the small file system of a 3DS program that holds its code (`.code`), its `icon` and
//! its `banner`. It is found in an NCCH, and holds at most ten files.
//!
//! The contents come out as stored. `.code` may be compressed (the NCCH extended header says so);
//! `cartnip-blz` decompresses it. Nothing is decrypted, and the SHA-256 hashes are handed out but
//! not checked.
//!
//! There is no signature, so parsing only requires what every ExeFS has: a whole header, names of
//! printable ASCII and offsets that are multiples of 0x200.
//!
//! Compared with pyctr 0.7.6, which read back the file written by `tools/make_fixtures.py`: names,
//! places, sizes, hashes and contents. Not tried on real files.
#![no_std]

use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};

const HEADER: u64 = 0x200;
const SLOTS: usize = 10;

/// An ExeFS.
#[derive(Debug, Clone, Copy)]
pub struct Exefs<B> {
    src: B,
    head: [u8; HEADER as usize],
}

/// One file of an [`Exefs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    name: [u8; 8],
    offset: u32,
    size: u32,
    hash: [u8; 32],
}

impl Entry {
    /// The name, such as `.code` or `icon`.
    pub fn name(&self) -> &[u8] {
        let end = self.name.iter().position(|&b| b == 0).unwrap_or(8);
        &self.name[..end]
    }

    /// Length of the contents in bytes.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// The SHA-256 that the header gives for the contents.
    pub fn hash(&self) -> [u8; 32] {
        self.hash
    }
}

impl<B: Bytes> Format<B> for Exefs<B> {
    fn parse(src: B) -> Result<Self> {
        let exefs = Exefs {
            head: src.array_at(0)?,
            src,
        };
        for entry in exefs.entries() {
            let name = entry.name();
            let padding = &entry.name[name.len()..];
            if name.is_empty()
                || !name.iter().all(u8::is_ascii_graphic)
                || padding.iter().any(|&b| b != 0)
            {
                return Err(Error::Invalid("ExeFS file name"));
            }
            if u64::from(entry.offset) % HEADER != 0 {
                return Err(Error::Invalid("ExeFS file is not aligned"));
            }
        }
        Ok(exefs)
    }
}

impl<B: Bytes> Probe<B> for Exefs<B> {
    fn probe(src: &B) -> Confidence {
        let Ok(exefs) = Exefs::parse(src.clone()) else {
            return Confidence::No;
        };
        // Without a signature this is never certain.
        let reserved = exefs.head[0xA0..0xC0].iter().all(|&b| b == 0);
        let fit = exefs.entries().all(|entry| exefs.data(&entry).is_ok());
        if reserved && fit && exefs.entries().next().is_some() {
            Confidence::Likely
        } else {
            Confidence::No
        }
    }
}

impl<B: Bytes> Exefs<B> {
    /// The files, in the order of the header. Unused slots are skipped.
    pub fn entries(&self) -> impl Iterator<Item = Entry> + '_ {
        (0..SLOTS).filter_map(|slot| {
            let at = slot * 0x10;
            if self.head[at..at + 0x10].iter().all(|&b| b == 0) {
                return None;
            }
            Some(Entry {
                name: le::array(&self.head, at),
                offset: le::u32(&self.head, at + 8),
                size: le::u32(&self.head, at + 12),
                // The hashes are stored backwards: the first file's is last.
                hash: le::array(&self.head, 0x1E0 - slot * 0x20),
            })
        })
    }

    /// The contents of a file.
    pub fn data(&self, entry: &Entry) -> Result<B> {
        self.src
            .slice(HEADER + u64::from(entry.offset), entry.size.into())
    }

    /// The contents of the file called `name`, or `None` if there is none.
    pub fn file(&self, name: &str) -> Result<Option<B>> {
        self.entries()
            .find(|entry| entry.name() == name.as_bytes())
            .map(|entry| self.data(&entry))
            .transpose()
    }
}

/// Adds [`as_exefs`](ExefsExt::as_exefs) to any bytes.
pub trait ExefsExt: Bytes {
    /// Interprets these bytes as an ExeFS.
    #[allow(clippy::wrong_self_convention)]
    fn as_exefs(self) -> Result<Exefs<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> ExefsExt for B {}
