//! DARC, the archive format used for 3DS layouts (`.arc`).
//!
//! Entries (names, where directories end, offsets, lengths and bytes) were compared with pk3DS's
//! own reader (`DARC`, commit 6daaca9), on fixtures written by our script and on 356 DARCs found
//! in the files of a decrypted Pokemon X (see the pull request). The paths `files` builds were
//! compared with ones rebuilt by a throwaway script on the real files, whose directories go one
//! level deep below `.`, and with what went into the fixtures, which nest deeper. pk3DS reads the
//! names in order and ignores the name offsets, we follow the offsets, and the names agree. Not
//! read: the version, the size fields of the header, and the data offset (files are found by the
//! offsets of their entries). The big-endian variant is refused. No DARC with more than one
//! directory level in a real file, and none with a name offset that is not in order, was tried.
#![no_std]

extern crate alloc;

use alloc::{string::String, vec, vec::Vec};
use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};

const DIR: u32 = 0x0100_0000;

/// Most path text a listing will produce. Names can be shared by many entries, so a small
/// damaged file could otherwise expand to gigabytes.
const MAX_PATH_TEXT: usize = 64 << 20;

/// A DARC archive.
#[derive(Debug, Clone, Copy)]
pub struct Darc<B> {
    src: B,
    table: B,
    count: u32,
}

/// A file or directory.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    name: u32,
    offset: u32,
    size: u32,
}

impl Entry {
    /// Whether this is a directory.
    pub fn is_dir(&self) -> bool {
        self.name & DIR != 0
    }

    /// For a directory, the index just past the last entry inside it.
    pub fn dir_end(&self) -> Option<u32> {
        self.is_dir().then_some(self.size)
    }
}

impl<B: Bytes> Format<B> for Darc<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"darc")?;
        let head: [u8; 0x1C] = src.array_at(0)?;
        if le::u16(&head, 4) != 0xFEFF {
            return Err(Error::Unsupported("big-endian DARC"));
        }
        let table = src.slice(le::u32(&head, 0x10).into(), le::u32(&head, 0x14).into())?;
        // The root directory spans every entry.
        let count = table.u32_at(8)?;
        if u64::from(count) * 12 > table.size() {
            return Err(Error::Invalid("DARC entry count"));
        }
        Ok(Darc { src, table, count })
    }
}

impl<B: Bytes> Probe<B> for Darc<B> {
    fn probe(src: &B) -> Confidence {
        match Darc::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(Error::Unsupported(_)) => Confidence::Likely,
            Err(_) => Confidence::No,
        }
    }
}

impl<B: Bytes> Darc<B> {
    /// Number of entries, including the root directory.
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are no entries at all.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// An entry by index. 0 is the root directory.
    pub fn entry(&self, index: usize) -> Result<Entry> {
        if index >= self.len() {
            return Err(Error::Invalid("no such entry"));
        }
        let raw: [u8; 12] = self.table.array_at(index as u64 * 12)?;
        Ok(Entry {
            name: le::u32(&raw, 0),
            offset: le::u32(&raw, 4),
            size: le::u32(&raw, 8),
        })
    }

    /// An entry's name.
    pub fn name(&self, entry: &Entry) -> Result<String> {
        let start = u64::from(self.count) * 12 + u64::from(entry.name & 0xFF_FFFF);
        let mut units = Vec::new();
        loop {
            match self.table.u16_at(start + units.len() as u64 * 2)? {
                0 => break,
                _ if units.len() == 0x400 => return Err(Error::Invalid("DARC name is too long")),
                unit => units.push(unit),
            }
        }
        Ok(String::from_utf16_lossy(&units))
    }

    /// A file's contents.
    pub fn data(&self, entry: &Entry) -> Result<B> {
        if entry.is_dir() {
            return Err(Error::Invalid("entry is a directory"));
        }
        self.src.slice(entry.offset.into(), entry.size.into())
    }

    /// Every file with its full path. The usual top directory, `.`, is part of the path.
    pub fn files(&self) -> Result<Vec<(String, B)>> {
        let mut out = Vec::new();
        let mut text = 0;
        // Directories that are still open: where they end, and their path.
        let mut open = vec![(self.len(), String::new())];
        for index in 1..self.len() {
            while open.len() > 1 && open.last().is_some_and(|&(end, _)| index >= end) {
                open.pop();
            }
            let (end, prefix) = open.last().ok_or(Error::Invalid("DARC directories"))?;
            let entry = self.entry(index)?;
            let path = alloc::format!("{prefix}{}", self.name(&entry)?);
            text += path.len();
            if text > MAX_PATH_TEXT {
                return Err(Error::Invalid("DARC directories"));
            }
            match entry.dir_end() {
                // Insisting on proper nesting also bounds how long paths can get.
                Some(inner) if inner as usize > *end || open.len() > 64 => {
                    return Err(Error::Invalid("DARC directories"))
                }
                Some(inner) => open.push((inner as usize, path + "/")),
                None => out.push((path, self.data(&entry)?)),
            }
        }
        Ok(out)
    }
}

/// Adds [`as_darc`](DarcExt::as_darc) to any bytes.
pub trait DarcExt: Bytes {
    /// Interprets these bytes as a DARC archive.
    #[allow(clippy::wrong_self_convention)]
    fn as_darc(self) -> Result<Darc<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> DarcExt for B {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_files() {
        // root { "d" { "a" }, "b" }
        let mut table = Vec::new();
        for word in [DIR, 0, 4, DIR | 2, 0, 3, 6, 0x60, 2, 10, 0x62, 3] {
            table.extend(u32::to_le_bytes(word));
        }
        for unit in "\0d\0a\0b\0".encode_utf16() {
            table.extend(unit.to_le_bytes());
        }
        let mut data = b"darc\xFF\xFE\x1C\0\0\0\0\x01".to_vec();
        for word in [0x65, 0x1C, table.len() as u32, 0x60] {
            data.extend(u32::to_le_bytes(word));
        }
        data.extend(table);
        data.resize(0x60, 0);
        data.extend(b"hibye");
        let darc = data.as_darc().unwrap();
        assert_eq!(
            darc.files().unwrap(),
            [("d/a".into(), &b"hi"[..]), ("b".into(), b"bye")]
        );
    }
}
