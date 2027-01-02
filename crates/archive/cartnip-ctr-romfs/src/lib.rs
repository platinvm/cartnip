//! RomFS, the read-only file system of a 3DS program.
//!
//! [`CtrRomfs`] opens both the form found in an NCCH, wrapped in an IVFC hash tree, and the bare
//! file system inside it (3dbrew calls it level 3). Nothing is decrypted, and the hashes are not
//! checked.
//!
//! Paths are looked up by walking the directory tree; the hash tables of the format are not used.
//! To keep damaged files from causing endless loops, every entry must name the directory that
//! lists it as its parent, a list of entries may not be longer than its table can hold, and names
//! are limited to 512 UTF-16 units. The last limit is a choice, not part of the format.
//!
//! Compared with pyctr 0.7.6, which read back the files written by `tools/make_fixtures.py`:
//! every path, and the place and size of every file, in both forms. pyctr does not write RomFS,
//! and no file written by another tool, nor a real one, was tried.
#![no_std]

extern crate alloc;

use alloc::{string::String, vec::Vec};
use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};

const NONE: u32 = u32::MAX;
const DIR_HEAD: usize = 0x18;
const FILE_HEAD: usize = 0x20;
const NAME_LIMIT: u32 = 0x400;

/// A RomFS.
#[derive(Debug, Clone, Copy)]
pub struct CtrRomfs<B> {
    dirs: B,
    files: B,
    data: B,
}

/// A directory of one [`CtrRomfs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dir {
    at: u32,
}

/// A file of one [`CtrRomfs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct File {
    at: u32,
    offset: u64,
    size: u64,
}

impl File {
    /// Length of the contents in bytes.
    #[must_use]
    pub fn size(&self) -> u64 {
        self.size
    }
}

impl<B: Bytes> Format<B> for CtrRomfs<B> {
    fn parse(src: B) -> Result<Self> {
        let magic: [u8; 4] = src.array_at(0)?;
        let wrapped = &magic == b"IVFC";
        let level3 = if wrapped {
            let head: [u8; 0x54] = src.array_at(0)?;
            if le::u32(&head, 4) != 0x10000 {
                return Err(Error::Invalid("IVFC magic number is not 0x10000"));
            }
            let block = le::u32(&head, 0x4C);
            if block > 24 {
                return Err(Error::Invalid("IVFC block size"));
            }
            let after_hashes = 0x60 + u64::from(le::u32(&head, 8));
            src.slice_from(after_hashes.next_multiple_of(1 << block))?
        } else if le::u32(&magic, 0) == 0x28 {
            src
        } else {
            return Err(Error::BadMagic {
                expected: *b"IVFC",
                found: magic,
            });
        };
        let head: [u8; 0x28] = level3.array_at(0)?;
        if le::u32(&head, 0) != 0x28 {
            return Err(Error::Invalid("header length"));
        }
        let table =
            |at: usize| level3.slice(le::u32(&head, at).into(), le::u32(&head, at + 4).into());
        Ok(CtrRomfs {
            dirs: table(0x0C)?,
            files: table(0x1C)?,
            data: level3.slice_from(le::u32(&head, 0x24).into())?,
        })
    }
}

impl<B: Bytes> Probe<B> for CtrRomfs<B> {
    fn probe(src: &B) -> Confidence {
        let agrees = || {
            // The root directory is its own parent.
            CtrRomfs::parse(src.clone()).is_ok_and(|romfs| {
                romfs
                    .dirs
                    .array_at::<DIR_HEAD>(0)
                    .is_ok_and(|root| le::u32(&root, 0) == 0)
            })
        };
        // Only the wrapped form has a magic number.
        if src.expect_magic(0, b"IVFC").is_ok() {
            Confidence::from_magic(src, 0, b"IVFC", agrees)
        } else {
            Confidence::unmarked(agrees())
        }
    }
}

/// The name that follows the fixed part of an entry, as stored: UTF-16LE.
fn raw_name<B: Bytes, const N: usize>(table: &B, at: u32) -> Result<B> {
    let len = table.u32_at(u64::from(at) + N as u64 - 4)?;
    if len % 2 != 0 || len > NAME_LIMIT {
        return Err(Error::Invalid("name length"));
    }
    table.slice(u64::from(at) + N as u64, len.into())
}

fn decode<B: Bytes>(name: B) -> Result<String> {
    let raw = name.read_all()?;
    let units = raw
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]));
    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .map_err(|_| Error::Invalid("name is not UTF-16"))
}

/// Follows a list of siblings that starts at `at`, all of which must belong to `parent`.
fn list<B: Bytes, const N: usize>(
    table: &B,
    parent: Dir,
    mut at: u32,
) -> Result<Vec<(u32, [u8; N])>> {
    let limit = table.size() / N as u64;
    let mut found = Vec::new();
    while at != NONE {
        let head: [u8; N] = table.array_at(at.into())?;
        if le::u32(&head, 0) != parent.at {
            return Err(Error::Invalid("entry is in the wrong directory"));
        }
        if found.len() as u64 >= limit {
            return Err(Error::Invalid("entries form a loop"));
        }
        found.push((at, head));
        at = le::u32(&head, 4);
    }
    Ok(found)
}

impl<B: Bytes> CtrRomfs<B> {
    /// The top directory.
    pub fn root(&self) -> Dir {
        Dir { at: 0 }
    }

    /// The directories directly inside `dir`, in stored order.
    pub fn dirs(&self, dir: Dir) -> Result<Vec<Dir>> {
        let first = self.dirs.u32_at(u64::from(dir.at) + 8)?;
        list::<B, DIR_HEAD>(&self.dirs, dir, first)?
            .into_iter()
            .map(|(at, _)| match at {
                // The root is nobody's child; allowing it would make the tree a loop.
                0 => Err(Error::Invalid("entries form a loop")),
                at => Ok(Dir { at }),
            })
            .collect()
    }

    /// The files directly inside `dir`, in stored order.
    pub fn files(&self, dir: Dir) -> Result<Vec<File>> {
        let first = self.dirs.u32_at(u64::from(dir.at) + 12)?;
        Ok(list::<B, FILE_HEAD>(&self.files, dir, first)?
            .into_iter()
            .map(|(at, head)| File {
                at,
                offset: le::u64(&head, 8),
                size: le::u64(&head, 16),
            })
            .collect())
    }

    /// The name of a directory. The name of the root is empty.
    pub fn dir_name(&self, dir: Dir) -> Result<String> {
        decode(raw_name::<B, DIR_HEAD>(&self.dirs, dir.at)?)
    }

    /// The name of a file.
    pub fn file_name(&self, file: File) -> Result<String> {
        decode(raw_name::<B, FILE_HEAD>(&self.files, file.at)?)
    }

    /// The contents of a file.
    pub fn data(&self, file: File) -> Result<B> {
        // Some empty files point anywhere.
        let offset = if file.size == 0 { 0 } else { file.offset };
        self.data.slice(offset, file.size)
    }

    /// The contents of the file at `path`, such as `/data/a.bin`, or `None` if there is none.
    ///
    /// Names are compared exactly, including case.
    pub fn file(&self, path: &str) -> Result<Option<B>> {
        let mut parts = path.split('/').filter(|part| !part.is_empty());
        let Some(mut name) = parts.next() else {
            return Ok(None);
        };
        let mut dir = self.root();
        for next in parts {
            let mut found = None;
            for child in self.dirs(dir)? {
                if matches(raw_name::<B, DIR_HEAD>(&self.dirs, child.at)?, name)? {
                    found = Some(child);
                    break;
                }
            }
            let Some(child) = found else { return Ok(None) };
            (dir, name) = (child, next);
        }
        for file in self.files(dir)? {
            if matches(raw_name::<B, FILE_HEAD>(&self.files, file.at)?, name)? {
                return self.data(file).map(Some);
            }
        }
        Ok(None)
    }
}

fn matches<B: Bytes>(stored: B, name: &str) -> Result<bool> {
    let wanted = name.encode_utf16().flat_map(u16::to_le_bytes);
    Ok(stored.read_all()?.iter().copied().eq(wanted))
}

cartnip_core::ext_trait! {
    /// Adds [`as_ctr_romfs`](CtrRomfsExt::as_ctr_romfs) to any bytes.
    pub trait CtrRomfsExt {
        /// Interprets these bytes as a 3DS RomFS.
        fn as_ctr_romfs -> CtrRomfs;
    }
}
