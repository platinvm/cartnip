//! NitroFS, the DS file system. Used by ROMs, and by NARC archives in the same form.
//!
//! * [`Ranges`]: the file allocation table (FAT), which says where each file is.
//! * [`NameTable`]: the file name table (FNT), which gives them names and directories.
//!
//! Compared with ndspy 4.2.0, which wrote the tables (`tools/make_fixtures.py`): the directory
//! tree (every path with its file id), lookups by path, and the byte ranges of every file of a
//! ROM. Every byte of the name table and of an allocation table was damaged, and every length cut:
//! damaged tables give errors. A listing of a small damaged table can still produce up to 64 MiB
//! of text, a limit that is a choice, not part of the format. Not tried on real files.
#![no_std]

extern crate alloc;

mod names;

pub use names::{Entry, Name, NameTable, Target};

use cartnip_core::{Bytes, Error, Result};

/// A table of `(start, end)` pairs, as used by ROMs and NARC archives.
#[derive(Debug, Clone, Copy)]
pub struct Ranges<B> {
    table: B,
}

impl<B: Bytes> Ranges<B> {
    /// Views bytes as a table. Each entry is 8 bytes.
    pub fn new(table: B) -> Self {
        Ranges { table }
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        (self.table.size() / 8) as usize
    }

    /// Whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Cuts entry `index` out of `data`.
    pub fn get(&self, index: usize, data: &B) -> Result<B> {
        let raw: [u8; 8] = self.table.array_at((index as u64).saturating_mul(8))?;
        let (start, end) = (
            cartnip_core::le::u32(&raw, 0),
            cartnip_core::le::u32(&raw, 4),
        );
        let len = end
            .checked_sub(start)
            .ok_or(Error::Invalid("file ends before it starts"))?;
        data.slice(start.into(), len.into())
    }
}
