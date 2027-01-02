//! SDAT, the archive that holds all of a DS game's sound.
//!
//! Entries come out as bytes. Open wave archives with `cartnip-swar`.
//!
//! The archive is written by ndspy 4.2.0, and names, empty slots and entry kinds are compared with
//! what ndspy reads back. Not checked: real game archives, the kinds that have no file (players,
//! groups and stream players), and the sizes in the header and the FILE block, which are not used.
#![no_std]

extern crate alloc;

use alloc::borrow::Cow;
use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};

/// The kinds of entry that are backed by a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Music (`SSEQ`).
    Sequence = 0,
    /// Sound effects (`SSAR`).
    SequenceArchive = 1,
    /// Instruments (`SBNK`).
    Bank = 2,
    /// Samples (`SWAR`).
    WaveArchive = 3,
    /// Streamed audio (`STRM`).
    Stream = 7,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Kind; 5] = [
        Kind::Sequence,
        Kind::SequenceArchive,
        Kind::Bank,
        Kind::WaveArchive,
        Kind::Stream,
    ];
}

/// A sound archive.
#[derive(Debug, Clone, Copy)]
pub struct Sdat<B> {
    src: B,
    names: Option<B>,
    info: B,
    fat: B,
}

impl<B: Bytes> Format<B> for Sdat<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"SDAT")?;
        let head: [u8; 0x30] = src.array_at(0)?;
        let block = |at: usize, magic: &[u8; 4]| -> Result<B> {
            let block = src.slice(le::u32(&head, at).into(), le::u32(&head, at + 4).into())?;
            block.expect_magic(0, magic)?;
            Ok(block)
        };
        let names = if le::u32(&head, 0x10) != 0 {
            Some(block(0x10, b"SYMB")?)
        } else {
            None
        };
        Ok(Sdat {
            names,
            info: block(0x18, b"INFO")?,
            fat: block(0x20, b"FAT ")?,
            src: src.clone(),
        })
    }
}

impl<B: Bytes> Probe<B> for Sdat<B> {
    fn probe(src: &B) -> Confidence {
        match Sdat::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(_) => Confidence::No,
        }
    }
}

/// Finds item `index` of list `kind` in a SYMB or INFO block. Zero offsets mark empty slots.
fn lookup<B: Bytes>(block: &B, kind: Kind, index: usize, stride: u64) -> Result<Option<u64>> {
    let list = u64::from(block.u32_at(8 + kind as u64 * 4)?);
    if list == 0 || index as u64 >= u64::from(block.u32_at(list)?) {
        return Ok(None);
    }
    let offset = block.u32_at(list + 4 + index as u64 * stride)?;
    Ok((offset != 0).then_some(offset.into()))
}

impl<B: Bytes> Sdat<B> {
    /// Number of slots for a kind of entry. Some may be empty.
    pub fn len(&self, kind: Kind) -> Result<usize> {
        match self.info.u32_at(8 + kind as u64 * 4)? {
            0 => Ok(0),
            list => {
                let count = self.info.u32_at(list.into())?;
                // The offsets follow; a damaged count would otherwise promise billions of slots.
                self.info.slice(u64::from(list) + 4, u64::from(count) * 4)?;
                Ok(count as usize)
            }
        }
    }

    /// An entry's description, whose layout depends on the kind. It starts with the file id.
    pub fn info(&self, kind: Kind, index: usize) -> Result<Option<B>> {
        match lookup(&self.info, kind, index, 4)? {
            Some(at) => self.info.slice_from(at).map(Some),
            None => Ok(None),
        }
    }

    /// An entry's name. Released games often leave names out.
    pub fn name(&self, kind: Kind, index: usize) -> Result<Option<B>> {
        let Some(names) = &self.names else {
            return Ok(None);
        };
        // Sequence archives have a second offset, to the names inside them.
        let stride = if kind == Kind::SequenceArchive { 8 } else { 4 };
        let Some(at) = lookup(names, kind, index, stride)? else {
            return Ok(None);
        };
        let text = names.slice_from(at)?;
        // Read in small steps so that files on disk are not loaded whole.
        let mut buf = [0; 64];
        let mut len = 0;
        loop {
            let n = (text.size() - len).min(64) as usize;
            if n == 0 {
                return Err(Error::Invalid("name does not end"));
            }
            text.read_at(len, &mut buf[..n])?;
            if let Some(end) = buf[..n].iter().position(|&b| b == 0) {
                return text.slice(0, len + end as u64).map(Some);
            }
            len += n as u64;
        }
    }

    /// An entry's file, or `None` for an empty slot.
    pub fn entry(&self, kind: Kind, index: usize) -> Result<Option<B>> {
        match self.info(kind, index)? {
            Some(info) => self.file(info.u16_at(0)?).map(Some),
            None => Ok(None),
        }
    }

    /// Number of files. Several entries can share one.
    pub fn file_count(&self) -> Result<usize> {
        Ok(self.fat.u32_at(8)? as usize)
    }

    /// A file by id.
    pub fn file(&self, id: u16) -> Result<B> {
        if usize::from(id) >= self.file_count()? {
            return Err(Error::Invalid("no such file"));
        }
        let raw: [u8; 8] = self.fat.array_at(12 + u64::from(id) * 16)?;
        self.src
            .slice(le::u32(&raw, 0).into(), le::u32(&raw, 4).into())
    }
}

/// Reads a name as text. Bytes that are not UTF-8 become U+FFFD, so two different names can give
/// the same text: compare the bytes if that matters. Names in SDAT files are ASCII.
pub fn name_to_string(name: &impl Bytes) -> Result<alloc::string::String> {
    let bytes: Cow<'_, [u8]> = name.read_all()?;
    Ok(alloc::string::String::from_utf8_lossy(&bytes).into_owned())
}

/// Adds [`as_sdat`](SdatExt::as_sdat) to any bytes.
pub trait SdatExt: Bytes {
    /// Interprets these bytes as a sound archive.
    #[allow(clippy::wrong_self_convention)]
    fn as_sdat(self) -> Result<Sdat<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> SdatExt for B {}
