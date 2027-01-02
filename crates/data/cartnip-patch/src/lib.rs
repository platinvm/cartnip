//! IPS, BPS and UPS, the patch files that ROM hackers share for games of any console.
//!
//! A patch turns one file (the source, a clean ROM) into another (the target, the hack) without
//! containing the game. This crate reads the three formats and applies them, and does not write them.
//!
//! * **IPS** (`PATCH`): a list of records, each a 24-bit offset and either bytes to write or a run of one
//!   byte. `EOF` ends the list, and three bytes after it may give a length to cut the result to. It has no
//!   checksums, so it cannot tell whether it is given the right source, and it cannot reach past 16 MiB.
//!   A record at the offset `0x454F46` cannot exist, as it looks like `EOF`.
//! * **BPS** (`BPS1`): sizes, a free-form metadata block, and actions that read from the source, from the patch
//!   itself, or from the source or the part of the target written so far. It carries the CRC-32 of the source,
//!   the target and the patch.
//! * **UPS** (`UPS1`): sizes, and blocks of "skip some bytes, then XOR the next ones", with the same three
//!   checksums. A UPS patch also works backwards: given the target, it gives back the source.
//!
//! ```
//! use cartnip_patch::{Patch, PatchExt};
//!
//! let patch = b"PATCH\x00\x00\x02\x00\x03abcEOF".to_vec();
//! let hacked = patch.as_patch()?.apply(b"0123456789")?;
//! assert_eq!(hacked, b"01abc56789");
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! # Limits
//!
//! * A patch is read and checked as a whole when it is opened: its own CRC-32 (BPS, UPS) and its
//!   record or block structure. What [`Patch::apply`] builds is never larger than [`DEFAULT_LIMIT`]
//!   (or the limit given to [`Patch::apply_with`]), and a BPS result only grows as the actions really
//!   produce bytes, so a patch that claims a huge target fails without costing that much. A UPS patch
//!   that claims a large target, and is applied to a source of the right size, does cost it (zeroed), up
//!   to the limit.
//! * [`Patch::apply`] refuses a source that is not the one the patch was made for, by size and CRC-32
//!   (BPS, UPS). IPS cannot tell. [`Patch::apply_with`] can skip the CRC-32 check, as the tools that
//!   "ignore checksums" do; the sizes are always checked.
//! * A header that a tool put in front of the ROM (an SNES copier header, for instance) is not removed.
//! * Not handled: IPS32 (`IPS32` and `EEOF`) and other extensions of IPS, and creating patches. The
//!   metadata of BPS is given as bytes ([`Patch::metadata`]), not read.
//!
//! # What was checked, and what was not
//!
//! Flips (Floating IPS, commit ff216a7, built from source) wrote the IPS and BPS patches (BPS in its
//! "delta" and "linear" styles, and one with metadata), for edits, runs, growth, shrinking, moved blocks
//! and a 70000-byte file, and applied all of them and the UPS ones (which the script writes, as Flips cannot
//! create UPS), forwards and backwards. This crate gives the same bytes. One small patch of each format was
//! also damaged in every byte (six values each, with the patch's own CRC-32 put right again, so that
//! the body is tested) and cut at every length, 1333 variants, and Flips and this crate accept and
//! refuse the same ones, with the same result when they accept. Every byte was also damaged without the
//! CRC fixed: no panic, and nothing over the limit.
//!
//! Not checked: any real patch or ROM (none was at hand), patches over 16 MiB (slow to make and keep),
//! UPS patches written by another program than the fixture script, and the time a huge patch takes.
#![no_std]

extern crate alloc;

use alloc::{vec, vec::Vec};
use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};

/// The most bytes [`Patch::apply`] will build: 512 MiB, more than any cartridge of a handheld console.
pub const DEFAULT_LIMIT: usize = 512 << 20;

/// Which format a patch is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    /// `PATCH` records.
    Ips,
    /// `BPS1`.
    Bps,
    /// `UPS1`.
    Ups,
}

#[derive(Debug, Clone, Copy)]
enum Info {
    Ips {
        /// Length of what the records reach, and the cut length if there is one.
        reach: u64,
        cut: Option<u64>,
    },
    Bps {
        source: u64,
        target: u64,
        meta: (u64, u64),
        actions: (u64, u64),
        crc: [u32; 3],
    },
    Ups {
        a: u64,
        b: u64,
        body: (u64, u64),
        crc: [u32; 3],
    },
}

/// An IPS, BPS or UPS patch.
#[derive(Debug, Clone, Copy)]
pub struct Patch<B> {
    src: B,
    info: Info,
}

/// The CRC-32 (IEEE, as in zip) of `data`.
#[must_use]
pub fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut t = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
                k += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    !data
        .iter()
        .fold(!0u32, |c, &b| TABLE[usize::from(c as u8 ^ b)] ^ (c >> 8))
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
    end: usize,
}

impl Cursor<'_> {
    fn byte(&mut self) -> Result<u8> {
        if self.pos < self.end {
            self.pos += 1;
            Ok(self.data[self.pos - 1])
        } else {
            Err(Error::Invalid("patch ends early"))
        }
    }

    fn take(&mut self, n: usize) -> Result<&[u8]> {
        if n <= self.end - self.pos {
            self.pos += n;
            Ok(&self.data[self.pos - n..self.pos])
        } else {
            Err(Error::Invalid("patch ends early"))
        }
    }

    /// The variable-length number of BPS and UPS.
    fn number(&mut self) -> Result<u64> {
        let (mut value, mut shift) = (0u64, 1u64);
        loop {
            let b = u64::from(self.byte()?);
            value = (b & 0x7F)
                .checked_mul(shift)
                .and_then(|x| value.checked_add(x))
                .ok_or(Error::Invalid("number too large"))?;
            if b & 0x80 != 0 {
                return Ok(value);
            }
            shift = shift
                .checked_mul(128)
                .ok_or(Error::Invalid("number too large"))?;
            value = value
                .checked_add(shift)
                .ok_or(Error::Invalid("number too large"))?;
        }
    }
}

impl<B: Bytes> Format<B> for Patch<B> {
    fn parse(src: B) -> Result<Self> {
        let data = src.read_all()?;
        let info = if data.starts_with(b"PATCH") {
            parse_ips(&data)?
        } else if data.starts_with(b"BPS1") {
            parse_bps(&data)?
        } else if data.starts_with(b"UPS1") {
            parse_ups(&data)?
        } else {
            return Err(Error::Invalid("not a patch"));
        };
        drop(data);
        Ok(Patch { src, info })
    }
}

impl<B: Bytes> Probe<B> for Patch<B> {
    fn probe(src: &B) -> Confidence {
        let Ok(magic) = src.array_at::<5>(0) else {
            return Confidence::No;
        };
        if !(magic == *b"PATCH" || magic[..4] == *b"BPS1" || magic[..4] == *b"UPS1") {
            return Confidence::No;
        }
        if Patch::parse(src.clone()).is_ok() {
            Confidence::Certain
        } else {
            Confidence::Likely
        }
    }
}

fn parse_ips(data: &[u8]) -> Result<Info> {
    let mut c = Cursor {
        data,
        pos: 5,
        end: data.len(),
    };
    let mut reach = 0u64;
    let be24 = |b: &[u8]| u64::from(b[0]) << 16 | u64::from(b[1]) << 8 | u64::from(b[2]);
    loop {
        let offset = be24(c.take(3)?);
        if offset == 0x45_4F46 {
            break;
        }
        let size = u64::from(u16::from_be_bytes(c.take(2)?.try_into().unwrap()));
        let written = if size == 0 {
            let run = u64::from(u16::from_be_bytes(c.take(2)?.try_into().unwrap()));
            if run == 0 {
                return Err(Error::Invalid("record of no bytes"));
            }
            c.take(1)?;
            run
        } else {
            c.take(size as usize)?;
            size
        };
        reach = reach.max(offset + written);
    }
    let cut = match c.end - c.pos {
        0 => None,
        3 => Some(be24(c.take(3)?)),
        _ => return Err(Error::Invalid("bytes after the end marker")),
    };
    Ok(Info::Ips { reach, cut })
}

fn footer(data: &[u8]) -> Result<[u32; 3]> {
    let crc = [
        le::u32(data, data.len() - 12),
        le::u32(data, data.len() - 8),
        le::u32(data, data.len() - 4),
    ];
    if crc32(&data[..data.len() - 4]) != crc[2] {
        return Err(Error::Invalid("patch checksum"));
    }
    Ok(crc)
}

fn parse_bps(data: &[u8]) -> Result<Info> {
    if data.len() < 4 + 3 + 12 {
        return Err(Error::Invalid("patch ends early"));
    }
    let crc = footer(data)?;
    let mut c = Cursor {
        data,
        pos: 4,
        end: data.len() - 12,
    };
    let (source, target, meta_len) = (c.number()?, c.number()?, c.number()?);
    let meta = (c.pos as u64, meta_len);
    if meta_len > (c.end - c.pos) as u64 {
        return Err(Error::Invalid("metadata size"));
    }
    let start = c.pos + meta_len as usize;
    Ok(Info::Bps {
        source,
        target,
        meta,
        actions: (start as u64, c.end as u64),
        crc,
    })
}

fn parse_ups(data: &[u8]) -> Result<Info> {
    if data.len() < 4 + 2 + 12 {
        return Err(Error::Invalid("patch ends early"));
    }
    let crc = footer(data)?;
    let mut c = Cursor {
        data,
        pos: 4,
        end: data.len() - 12,
    };
    let (a, b) = (c.number()?, c.number()?);
    let body = (c.pos as u64, c.end as u64);
    while c.pos < c.end {
        c.number()?;
        while c.byte()? != 0 {}
    }
    Ok(Info::Ups { a, b, body, crc })
}

impl<B: Bytes> Patch<B> {
    /// Which format the patch is.
    #[must_use]
    pub fn kind(&self) -> Kind {
        match self.info {
            Info::Ips { .. } => Kind::Ips,
            Info::Bps { .. } => Kind::Bps,
            Info::Ups { .. } => Kind::Ups,
        }
    }

    /// The size the source must have. BPS has one; a UPS patch has two sizes and works in both
    /// directions, so this is the first of them; IPS has none.
    #[must_use]
    pub fn source_size(&self) -> Option<u64> {
        match self.info {
            Info::Ips { .. } => None,
            Info::Bps { source, .. } => Some(source),
            Info::Ups { a, .. } => Some(a),
        }
    }

    /// The size of the result, which BPS and UPS (forwards) give; IPS has none.
    #[must_use]
    pub fn target_size(&self) -> Option<u64> {
        match self.info {
            Info::Ips { .. } => None,
            Info::Bps { target, .. } => Some(target),
            Info::Ups { b, .. } => Some(b),
        }
    }

    /// The length an IPS patch cuts the result to, if it says so.
    #[must_use]
    pub fn cut(&self) -> Option<u64> {
        match self.info {
            Info::Ips { cut, .. } => cut,
            _ => None,
        }
    }

    /// The CRC-32 of the source, the target and the patch, as the patch states them (BPS, UPS).
    #[must_use]
    pub fn checksums(&self) -> Option<[u32; 3]> {
        match self.info {
            Info::Ips { .. } => None,
            Info::Bps { crc, .. } | Info::Ups { crc, .. } => Some(crc),
        }
    }

    /// The metadata block of a BPS patch, in whatever form its tool wrote it (often XML).
    pub fn metadata(&self) -> Result<Option<B>> {
        match self.info {
            Info::Bps { meta, .. } => self.src.slice(meta.0, meta.1).map(Some),
            _ => Ok(None),
        }
    }

    /// Applies the patch to `source`, checking that it is the right one (BPS, UPS) and that the result
    /// is what the patch says (the CRC-32 of the target). A UPS patch applied to its own target gives
    /// back the source.
    pub fn apply(&self, source: &[u8]) -> Result<Vec<u8>> {
        self.apply_with(source, DEFAULT_LIMIT, true)
    }

    /// Like [`apply`](Patch::apply), with the most bytes the result may have, and whether to check the
    /// CRC-32 of the source and the result. The sizes are always checked.
    pub fn apply_with(&self, source: &[u8], limit: usize, verify: bool) -> Result<Vec<u8>> {
        let data = self.src.read_all()?;
        match self.info {
            Info::Ips { reach, cut } => apply_ips(&data, source, reach, cut, limit),
            Info::Bps {
                source: size,
                target,
                actions,
                crc,
                ..
            } => {
                if source.len() as u64 != size {
                    return Err(Error::Invalid("source size"));
                }
                if verify && crc32(source) != crc[0] {
                    return Err(Error::Invalid("source checksum"));
                }
                let out = apply_bps(&data, source, target, actions, limit)?;
                if verify && crc32(&out) != crc[1] {
                    return Err(Error::Invalid("target checksum"));
                }
                Ok(out)
            }
            Info::Ups { a, b, body, crc } => {
                let (len, backwards) = if source.len() as u64 == a {
                    (b, false)
                } else if source.len() as u64 == b {
                    (a, true)
                } else {
                    return Err(Error::Invalid("source size"));
                };
                let len = usize::try_from(len)
                    .ok()
                    .filter(|&n| n <= limit)
                    .ok_or(Error::Unsupported("result larger than the limit"))?;
                let out = apply_ups(&data, source, len, body);
                if verify {
                    let (cs, ct) = (crc32(source), crc32(&out));
                    let forwards = (cs, ct) == (crc[0], crc[1]);
                    let reverse = (cs, ct) == (crc[1], crc[0]);
                    // With equal sizes the direction cannot be told from the size.
                    let ok = if a == b {
                        forwards || reverse
                    } else if backwards {
                        reverse
                    } else {
                        forwards
                    };
                    if !ok {
                        return Err(Error::Invalid("checksum"));
                    }
                }
                Ok(out)
            }
        }
    }
}

fn apply_ips(
    patch: &[u8],
    source: &[u8],
    reach: u64,
    cut: Option<u64>,
    limit: usize,
) -> Result<Vec<u8>> {
    let len = reach.max(source.len() as u64);
    if len > limit as u64 {
        return Err(Error::Unsupported("result larger than the limit"));
    }
    let mut out = vec![0; len as usize];
    out[..source.len()].copy_from_slice(source);
    let mut c = Cursor {
        data: patch,
        pos: 5,
        end: patch.len(),
    };
    loop {
        let b = c.take(3)?;
        let offset = usize::from(b[0]) << 16 | usize::from(b[1]) << 8 | usize::from(b[2]);
        if offset == 0x45_4F46 {
            break;
        }
        let size = usize::from(u16::from_be_bytes(c.take(2)?.try_into().unwrap()));
        if size == 0 {
            let run = usize::from(u16::from_be_bytes(c.take(2)?.try_into().unwrap()));
            let value = c.byte()?;
            out[offset..offset + run].fill(value);
        } else {
            out[offset..offset + size].copy_from_slice(c.take(size)?);
        }
    }
    if let Some(cut) = cut.filter(|&cut| cut < len) {
        out.truncate(cut as usize);
    }
    Ok(out)
}

fn apply_bps(
    patch: &[u8],
    source: &[u8],
    target: u64,
    actions: (u64, u64),
    limit: usize,
) -> Result<Vec<u8>> {
    let target = usize::try_from(target)
        .ok()
        .filter(|&n| n <= limit)
        .ok_or(Error::Unsupported("result larger than the limit"))?;
    let mut c = Cursor {
        data: patch,
        pos: actions.0 as usize,
        end: actions.1 as usize,
    };
    let mut out: Vec<u8> = Vec::new();
    let (mut source_at, mut target_at) = (0i64, 0i64);
    while c.pos < c.end {
        let word = c.number()?;
        let len = usize::try_from(word >> 2)
            .ok()
            .and_then(|n| n.checked_add(1))
            .filter(|&n| n <= target - out.len())
            .ok_or(Error::Invalid("action runs past the target"))?;
        match word & 3 {
            0 => {
                let from = source
                    .get(out.len()..out.len() + len)
                    .ok_or(Error::Invalid("read past the source"))?;
                out.extend_from_slice(from);
            }
            1 => out.extend_from_slice(c.take(len)?),
            kind => {
                let delta = c.number()?;
                let step = i64::try_from(delta >> 1).map_err(|_| Error::Invalid("offset"))?;
                let at = if kind == 2 {
                    &mut source_at
                } else {
                    &mut target_at
                };
                *at = if delta & 1 != 0 {
                    at.checked_sub(step)
                } else {
                    at.checked_add(step)
                }
                .ok_or(Error::Invalid("offset"))?;
                let from =
                    usize::try_from(*at).map_err(|_| Error::Invalid("offset before the start"))?;
                *at = at.checked_add(len as i64).ok_or(Error::Invalid("offset"))?;
                if kind == 2 {
                    let bytes = source
                        .get(from..from.saturating_add(len))
                        .ok_or(Error::Invalid("copy past the source"))?;
                    out.extend_from_slice(bytes);
                } else if from >= out.len() {
                    return Err(Error::Invalid("copy from beyond the target written"));
                } else if from + len <= out.len() {
                    out.extend_from_within(from..from + len);
                } else {
                    for i in 0..len {
                        out.push(out[from + i]);
                    }
                }
            }
        }
    }
    if out.len() != target {
        return Err(Error::Invalid("patch ends before the target"));
    }
    Ok(out)
}

#[allow(clippy::needless_range_loop)]
fn apply_ups(patch: &[u8], source: &[u8], len: usize, body: (u64, u64)) -> Vec<u8> {
    let mut out = vec![0u8; len];
    let mut c = Cursor {
        data: patch,
        pos: body.0 as usize,
        end: body.1 as usize,
    };
    let at = |i: usize| source.get(i).copied().unwrap_or(0);
    let mut pos = 0usize;
    // The body was walked when the patch was opened, so these reads do not fail.
    while c.pos < c.end {
        let skip = c.number().unwrap_or(0);
        let stop = usize::try_from(skip).map_or(usize::MAX, |s| pos.saturating_add(s));
        for i in pos..stop.min(len) {
            out[i] = at(i);
        }
        pos = stop;
        loop {
            let x = c.byte().unwrap_or(0);
            if pos < len {
                out[pos] = at(pos) ^ x;
            }
            pos = pos.saturating_add(1);
            if x == 0 {
                break;
            }
        }
    }
    for i in pos.min(len)..len {
        out[i] = at(i);
    }
    out
}

cartnip_core::ext_trait! {
    /// Adds [`as_patch`](PatchExt::as_patch) to any bytes.
    pub trait PatchExt {
        /// Interprets these bytes as an IPS, BPS or UPS patch.
        fn as_patch -> Patch;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn numbers() {
        let mut c = Cursor {
            data: &[0x80, 0x00, 0x81, 0xFF],
            pos: 0,
            end: 4,
        };
        assert_eq!(c.number().unwrap(), 0);
        assert_eq!(c.number().unwrap(), 256);
        assert_eq!(c.number().unwrap(), 127);
        let mut c = Cursor {
            data: &[0; 12],
            pos: 0,
            end: 12,
        };
        assert!(c.number().is_err());
    }

    #[test]
    fn ips_records() {
        let patch = b"PATCH\x00\x00\x02\x00\x03abc\x00\x00\x08\x00\x00\x00\x02xEOF";
        let out = patch.as_patch().unwrap().apply(b"0123456789").unwrap();
        assert_eq!(out, b"01abc567xx");
        let grown = b"PATCH\x00\x00\x0A\x00\x01zEOF"
            .as_patch()
            .unwrap()
            .apply(b"01")
            .unwrap();
        assert_eq!(grown.len(), 11);
        let cut = b"PATCHEOF\x00\x00\x03"
            .as_patch()
            .unwrap()
            .apply(b"0123")
            .unwrap();
        assert_eq!(cut, b"012");
        assert!(b"PATCHEOF\x00".as_patch().is_err());
        assert!(b"PATCH\x00\x00\x00\x00\x00\x00\x00EOF".as_patch().is_err());
    }
}
