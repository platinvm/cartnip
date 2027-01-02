//! GARC, an archive format used by several 3DS games. Versions 4 and 6.
//!
//! An entry normally holds one file, but can hold up to 32 variants (often languages), each in
//! a numbered slot. Files are usually LZ11-compressed on top.
//!
//! Entries and files were compared with pk3DS's own reader (`GARC.UnpackGARC`, commit 6daaca9), on
//! fixtures written by our script and by pk3DS's packer, and on all 272 GARCs of a decrypted
//! Pokemon X (see the pull request for the counts). Only version 4 was tried on real files. Not
//! read: the file and data sizes in the header, the largest-file and padding fields, and the file
//! counts of the tables. pk3DS reads the tables one after another and ignores the offset table, we
//! follow it, and the files agree. Damaged and cut files give errors.
#![no_std]

use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};

/// A GARC archive.
#[derive(Debug, Clone, Copy)]
pub struct Garc<B> {
    offsets: B,
    entries: B,
    data: B,
    version: u16,
}

impl<B: Bytes> Format<B> for Garc<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"CRAG")?;
        let head: [u8; 0x18] = src.array_at(0)?;
        let version = le::u16(&head, 10);
        if !matches!(version, 0x400 | 0x600) {
            return Err(Error::Unsupported("GARC version"));
        }
        let fato = u64::from(le::u32(&head, 4));
        src.expect_magic(fato, b"OTAF")?;
        let count = src.u16_at(fato + 8)?;
        let fatb = fato + u64::from(src.u32_at(fato + 4)?);
        src.expect_magic(fatb, b"BTAF")?;
        let entries_len = src
            .u32_at(fatb + 4)?
            .checked_sub(12)
            .ok_or(Error::Invalid("BTAF size"))?;
        Ok(Garc {
            offsets: src.slice(fato + 12, u64::from(count) * 4)?,
            entries: src.slice(fatb + 12, entries_len.into())?,
            data: src.slice_from(le::u32(&head, 0x10).into())?,
            version,
        })
    }
}

impl<B: Bytes> Probe<B> for Garc<B> {
    fn probe(src: &B) -> Confidence {
        match Garc::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(Error::Unsupported(_)) => Confidence::Likely,
            Err(_) => Confidence::No,
        }
    }
}

/// One entry of a [`Garc`].
#[derive(Debug, Clone, Copy)]
pub struct Entry<B> {
    slots: u32,
    ranges: B,
    data: B,
}

impl<B: Bytes> Garc<B> {
    /// Format version: `0x400` or `0x600`.
    pub fn version(&self) -> u16 {
        self.version
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        (self.offsets.size() / 4) as usize
    }

    /// Whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// An entry by index.
    pub fn entry(&self, index: usize) -> Result<Entry<B>> {
        let at = u64::from(self.offsets.u32_at((index as u64).saturating_mul(4))?);
        let slots = self.entries.u32_at(at)?;
        let ranges = self
            .entries
            .slice(at + 4, u64::from(slots.count_ones()) * 12)?;
        Ok(Entry {
            slots,
            ranges,
            data: self.data.clone(),
        })
    }

    /// The first file of an entry. For most archives, that is the only one.
    pub fn file(&self, index: usize) -> Result<B> {
        let entry = self.entry(index)?;
        let slot = entry.slots.trailing_zeros();
        entry
            .get(slot)?
            .ok_or(Error::Invalid("GARC entry is empty"))
    }

    /// The first file of every entry.
    pub fn files(&self) -> impl ExactSizeIterator<Item = Result<B>> + '_ {
        (0..self.len()).map(|i| self.file(i))
    }
}

impl<B: Bytes> Entry<B> {
    /// A bit for each slot in use.
    pub fn slots(&self) -> u32 {
        self.slots
    }

    /// The file in a slot, or `None` if the slot is empty.
    pub fn get(&self, slot: u32) -> Result<Option<B>> {
        if slot >= 32 || self.slots & 1 << slot == 0 {
            return Ok(None);
        }
        let before = (self.slots & ((1 << slot) - 1)).count_ones();
        // Start, padded end, real length.
        let raw: [u8; 12] = self.ranges.array_at(u64::from(before) * 12)?;
        self.data
            .slice(le::u32(&raw, 0).into(), le::u32(&raw, 8).into())
            .map(Some)
    }

    /// The files in use, with their slots.
    pub fn files(&self) -> impl Iterator<Item = Result<(u32, B)>> + '_ {
        (0..32).filter_map(|slot| Some(self.get(slot).transpose()?.map(|data| (slot, data))))
    }
}

/// Adds [`as_garc`](GarcExt::as_garc) to any bytes.
pub trait GarcExt: Bytes {
    /// Interprets these bytes as a GARC archive.
    #[allow(clippy::wrong_self_convention)]
    fn as_garc(self) -> Result<Garc<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> GarcExt for B {}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    /// Entry 0: "one". Entry 1: "two" in slot 0 and "4" in slot 2.
    fn garc() -> Vec<u8> {
        let words =
            |out: &mut Vec<u8>, w: &[u32]| w.iter().for_each(|w| out.extend(w.to_le_bytes()));
        let mut g = b"CRAG".to_vec();
        words(&mut g, &[0x1C, 0x0400_FEFF, 4, 0x70, 0x7C, 4]);
        g.extend(b"OTAF");
        words(&mut g, &[20, 0xFFFF_0002, 0, 16]);
        g.extend(b"BTAF");
        words(&mut g, &[56, 2, 1, 0, 4, 3, 0b101, 4, 8, 3, 8, 12, 1]);
        g.extend(b"BMIF");
        words(&mut g, &[12, 12]);
        g.resize(0x70, 0);
        g.extend(b"one\xFFtwo\xFF4\xFF\xFF\xFF");
        g
    }

    #[test]
    fn entries_and_slots() {
        let data = garc();
        let garc = data.as_garc().unwrap();
        assert_eq!(
            garc.files().collect::<Result<Vec<_>>>().unwrap(),
            [b"one", b"two"]
        );
        let entry = garc.entry(1).unwrap();
        assert_eq!(
            entry.files().map(Result::unwrap).collect::<Vec<_>>(),
            [(0, &b"two"[..]), (2, b"4")]
        );
        assert_eq!(entry.get(1).unwrap(), None);
        assert_eq!(entry.get(99).unwrap(), None);
        assert!(garc.entry(2).is_err());
    }
}
