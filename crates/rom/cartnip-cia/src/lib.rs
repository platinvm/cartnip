//! CIA, an installable 3DS title.
//!
//! Nothing here decrypts.
//!
//! # What was checked, and what was not
//!
//! Two synthetic files (both signature types, a meta section, an encrypted content, and a content
//! that the file leaves out) read back by pyctr 0.7.6 agree with this crate in every offset and
//! size, and every byte of them damaged and every length cut gives an error or a result, never a
//! panic. There is no magic number, so [`Probe`](cartnip_core::Probe) says at most `Likely`. Not
//! checked: any real CIA (none was available), the signatures, and encrypted contents.
#![no_std]

use cartnip_core::{be, le, Bytes, Error, Format, Result};

/// An installable title (`.cia`).
#[derive(Debug, Clone, Copy)]
pub struct Cia<B> {
    src: B,
    certificates: (u64, u64),
    ticket: (u64, u64),
    tmd: (u64, u64),
    content: (u64, u64),
    meta: (u64, u64),
}

/// One of the NCCHs in a [`Cia`].
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Content<B> {
    /// Content id, used in the file names of an installed title.
    pub id: u32,
    /// 0 is the program, 1 the manual, 2 the download play child.
    pub index: u16,
    /// Whether the title's key was used on it. This is separate from NCCH encryption.
    pub encrypted: bool,
    /// The content itself.
    pub data: B,
}

impl<B: Bytes> Format<B> for Cia<B> {
    fn parse(src: B) -> Result<Self> {
        let head: [u8; 0x20] = src.array_at(0)?;
        let header_size = le::u32(&head, 0);
        if header_size != 0x2020 {
            return Err(Error::Invalid("header size"));
        }
        // The header does not store offsets: sections follow each other, 64-byte aligned.
        let mut end = u64::from(header_size);
        let mut place = |len: u64| -> Result<(u64, u64)> {
            let start = end.next_multiple_of(64);
            end = start
                .checked_add(len)
                .filter(|&end| end <= src.size())
                .ok_or(Error::OutOfBounds {
                    offset: start,
                    len,
                    size: src.size(),
                })?;
            Ok((start, len))
        };
        let certificates = place(le::u32(&head, 0x08).into())?;
        let ticket = place(le::u32(&head, 0x0C).into())?;
        let tmd = place(le::u32(&head, 0x10).into())?;
        let content = place(le::u64(&head, 0x18))?;
        let meta = match le::u32(&head, 0x14) {
            0 => (0, 0),
            len => place(len.into())?,
        };
        Ok(Cia {
            src,
            certificates,
            ticket,
            tmd,
            content,
            meta,
        })
    }
}

impl<B: Bytes> Cia<B> {
    fn part(&self, (offset, len): (u64, u64)) -> Result<B> {
        self.src.slice(offset, len)
    }

    /// The certificate chain.
    pub fn certificates(&self) -> Result<B> {
        self.part(self.certificates)
    }

    /// The ticket, which holds the title key.
    pub fn ticket(&self) -> Result<B> {
        self.part(self.ticket)
    }

    /// The title metadata, which lists the contents.
    pub fn tmd(&self) -> Result<B> {
        self.part(self.tmd)
    }

    /// Dependencies and a copy of the icon, if present.
    pub fn meta(&self) -> Result<Option<B>> {
        if self.meta.1 == 0 {
            return Ok(None);
        }
        self.part(self.meta).map(Some)
    }

    /// The contents included in this file. Ones the metadata lists but the file leaves out
    /// are skipped. Stops after the first error.
    pub fn contents(&self) -> Result<impl Iterator<Item = Result<Content<B>>> + '_> {
        let tmd = self.tmd()?;
        // Signed data: big-endian, after a signature whose size depends on its type.
        let body = match tmd.u32_be_at(0)? {
            0x1_0000 | 0x1_0003 => 0x240,
            0x1_0001 | 0x1_0004 => 0x140,
            0x1_0002 | 0x1_0005 => 0x80,
            _ => return Err(Error::Invalid("signature type")),
        };
        let count = tmd.u16_be_at(body + 0x9E)?;
        let records = tmd.slice(body + 0xC4 + 64 * 0x24, u64::from(count) * 0x30)?;
        let content = self.part(self.content)?;
        let mut next = 0;
        let mut pos = 0;
        let mut failed = false;
        Ok(core::iter::from_fn(move || {
            while next < count && !failed {
                let item = self
                    .content_at(&records, next, &content, &mut pos)
                    .transpose();
                next += 1;
                failed = matches!(item, Some(Err(_)));
                if item.is_some() {
                    return item;
                }
            }
            None
        }))
    }

    fn content_at(
        &self,
        records: &B,
        n: u16,
        all: &B,
        pos: &mut u64,
    ) -> Result<Option<Content<B>>> {
        let raw: [u8; 16] = records.array_at(u64::from(n) * 0x30)?;
        let index = be::u16(&raw, 4);
        // A bitmap in the CIA header says which contents are included.
        let present = self.src.u8_at(0x20 + u64::from(index / 8))?;
        if present & (0x80 >> (index % 8)) == 0 {
            return Ok(None);
        }
        let data = all.slice(*pos, be::u64(&raw, 8))?;
        *pos += data.size();
        Ok(Some(Content {
            id: be::u32(&raw, 0),
            index,
            encrypted: raw[7] & 1 != 0,
            data,
        }))
    }
}

impl<B: Bytes> cartnip_core::Probe<B> for Cia<B> {
    fn probe(src: &B) -> cartnip_core::Confidence {
        // There is no magic number, and zeros make a valid header. Contents that all fit are
        // the most that can be said.
        cartnip_core::Confidence::unmarked(
            Cia::parse(src.clone()).is_ok_and(|cia| cia.contents().is_ok()),
        )
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_cia`](CiaExt::as_cia) to any bytes.
    pub trait CiaExt {
        /// Interprets these bytes as an installable title.
        fn as_cia -> Cia;
    }
}
