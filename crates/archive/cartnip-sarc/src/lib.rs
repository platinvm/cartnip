//! SARC, an archive format used from late 3DS games on, and on later consoles.
//!
//! Both byte orders are supported.
//!
//! # What was checked, and what was not
//!
//! Archives written by oead 1.3.0 (Nintendo's SARC code), little and big endian, with and without
//! alignment and with two paths that share a hash, were read back and every file compared with
//! what oead found. Every byte of them was damaged and every length cut: the result is an error
//! or a file inside the archive, never a panic, and names are read with one bounded read. Not
//! checked: archives without names (only their hashes are handed out), names that are not UTF-8,
//! any archive written by something other than oead, and any real game file (none of the local
//! ROMs has one).
#![no_std]

use cartnip_core::{Bytes, Error, Format, Result};

/// A SARC archive.
#[derive(Debug, Clone, Copy)]
pub struct Sarc<B> {
    nodes: B,
    names: B,
    data: B,
    hash_key: u32,
    big: bool,
}

/// One file's record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Node {
    /// Hash of the full path.
    pub hash: u32,
    name: Option<u32>,
    start: u32,
    end: u32,
}

fn u16_at(src: &impl Bytes, at: u64, big: bool) -> Result<u16> {
    Ok(if big {
        src.u16_be_at(at)?
    } else {
        src.u16_at(at)?
    })
}

fn word(raw: &[u8; 4], big: bool) -> u32 {
    if big {
        u32::from_be_bytes(*raw)
    } else {
        u32::from_le_bytes(*raw)
    }
}

fn u32_at(src: &impl Bytes, at: u64, big: bool) -> Result<u32> {
    Ok(word(&src.array_at(at)?, big))
}

impl<B: Bytes> Format<B> for Sarc<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"SARC")?;
        let big = match src.array_at(6)? {
            [0xFF, 0xFE] => false,
            [0xFE, 0xFF] => true,
            _ => return Err(Error::Invalid("byte order")),
        };
        let sfat = u64::from(u16_at(&src, 4, big)?);
        src.expect_magic(sfat, b"SFAT")?;
        let count = u64::from(u16_at(&src, sfat + 6, big)?);
        let nodes = src.slice(sfat + 12, count * 16)?;
        let sfnt = sfat + 12 + count * 16;
        src.expect_magic(sfnt, b"SFNT")?;
        let data_at = u64::from(u32_at(&src, 12, big)?);
        let names_len = data_at
            .checked_sub(sfnt + 8)
            .ok_or(Error::Invalid("data offset"))?;
        Ok(Sarc {
            nodes,
            names: src.slice(sfnt + 8, names_len)?,
            data: src.slice_from(data_at)?,
            hash_key: u32_at(&src, sfat + 8, big)?,
            big,
        })
    }
}

cartnip_core::probe_by_magic!(Sarc, b"SARC");

impl<B: Bytes> Sarc<B> {
    /// Number of files.
    pub fn len(&self) -> usize {
        (self.nodes.size() / 16) as usize
    }

    /// Whether there are no files.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// A record by index. They are sorted by hash.
    pub fn node(&self, index: usize) -> Result<Node> {
        let raw: [u8; 16] = self.nodes.array_at((index as u64).saturating_mul(16))?;
        let field = |i: usize| word(&[raw[i], raw[i + 1], raw[i + 2], raw[i + 3]], self.big);
        let name = field(4);
        Ok(Node {
            hash: field(0),
            name: (name >> 24 != 0).then_some((name & 0xFF_FFFF) * 4),
            start: field(8),
            end: field(12),
        })
    }

    /// A file's full path, or `None` if the archive only stores its hash.
    pub fn name(&self, node: &Node) -> Result<Option<B>> {
        let Some(at) = node.name else { return Ok(None) };
        let text = self.names.slice_from(at.into())?;
        // One read of at most 4096 bytes, not one per byte: the source may be a file.
        let window = text.bytes_at(0, text.size().min(0x1000))?;
        match window.iter().position(|&byte| byte == 0) {
            Some(len) => text.slice(0, len as u64).map(Some),
            // The archive ends before the name does, or the name is too long.
            None if text.size() < 0x1000 => Err(text.u8_at(text.size()).unwrap_err()),
            None => Err(Error::Invalid("name is too long")),
        }
    }

    /// A file's contents.
    pub fn data(&self, node: &Node) -> Result<B> {
        let len = node
            .end
            .checked_sub(node.start)
            .ok_or(Error::Invalid("file ends before it starts"))?;
        self.data.slice(node.start.into(), len.into())
    }

    /// The hash this archive uses for a path.
    pub fn hash(&self, path: &str) -> u32 {
        // Bytes are sign-extended, like `char` on the original compiler.
        path.bytes().fold(0u32, |h, b| {
            h.wrapping_mul(self.hash_key).wrapping_add(b as i8 as u32)
        })
    }

    /// A file by full path, found by binary search.
    pub fn file(&self, path: &str) -> Result<Option<B>> {
        let hash = self.hash(path);
        let (mut low, mut high) = (0, self.len());
        while low < high {
            let middle = low + (high - low) / 2;
            if self.node(middle)?.hash < hash {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        // Different paths can share a hash; names tell them apart when present.
        for index in low..self.len() {
            let node = self.node(index)?;
            if node.hash != hash {
                break;
            }
            let matches = match self.name(&node)? {
                Some(name) => *name.read_all()? == *path.as_bytes(),
                None => true,
            };
            if matches {
                return self.data(&node).map(Some);
            }
        }
        Ok(None)
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_sarc`](SarcExt::as_sarc) to any bytes.
    pub trait SarcExt {
        /// Interprets these bytes as a SARC archive.
        fn as_sarc -> Sarc;
    }
}
