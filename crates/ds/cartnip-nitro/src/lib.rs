//! The container most DS files share: a signature, a version and a list of tagged sections.
//!
//! NARC, NCLR, NCGR, NSCR, NCER and others start this way.
//!
//! Compared with ndspy 4.2.0 on a NARC it wrote, and every byte of it was damaged and every
//! length cut. Not tried on real files. Not checked: the byte order mark and the file size
//! field (a size that cannot be right is ignored), and files with other header sizes than 16
//! are refused.
#![no_std]

use cartnip_core::{le, Bytes, Error, Result};

/// A file made of a 16-byte header and tagged sections.
#[derive(Debug, Clone, Copy)]
pub struct NitroFile<B> {
    src: B,
    magic: [u8; 4],
    version: u16,
    count: u16,
}

/// A tagged part of a [`NitroFile`].
#[derive(Debug, Clone, Copy)]
pub struct Section<B> {
    /// The tag as stored. Most DS formats store it reversed: the `PLTT` section reads `TTLP`.
    pub magic: [u8; 4],
    /// The contents, without the 8-byte section header.
    pub data: B,
}

impl<B: Bytes> NitroFile<B> {
    /// Reads the header, requiring the signature `magic` (as stored, so often reversed).
    pub fn open(src: B, magic: &[u8; 4]) -> Result<Self> {
        src.expect_magic(0, magic)?;
        let header: [u8; 16] = src.array_at(0)?;
        if le::u16(&header, 12) != 16 {
            return Err(Error::Invalid("section header size"));
        }
        // The stored size may leave out trailing padding. One that cannot be right is ignored,
        // as each section is checked against the real size anyway.
        let size = u64::from(le::u32(&header, 8));
        let src = if size >= 16 && size <= src.size() {
            src.slice(0, size)?
        } else {
            src
        };
        Ok(NitroFile {
            src,
            magic: *magic,
            version: le::u16(&header, 6),
            count: le::u16(&header, 14),
        })
    }

    /// The signature as stored.
    pub fn magic(&self) -> [u8; 4] {
        self.magic
    }

    /// Format version.
    pub fn version(&self) -> u16 {
        self.version
    }

    /// All sections in order. Stops after the first one that does not fit.
    pub fn sections(&self) -> impl Iterator<Item = Result<Section<B>>> + '_ {
        let mut pos = 16;
        let mut left = self.count;
        core::iter::from_fn(move || {
            left = left.checked_sub(1)?;
            let section = self.section_at(pos);
            match &section {
                Ok(section) => pos += section.data.size() + 8,
                Err(_) => left = 0,
            }
            Some(section)
        })
    }

    fn section_at(&self, pos: u64) -> Result<Section<B>> {
        let header: [u8; 8] = self.src.array_at(pos)?;
        let size = u64::from(le::u32(&header, 4));
        let len = size.checked_sub(8).ok_or(Error::Invalid("section size"))?;
        Ok(Section {
            magic: le::array(&header, 0),
            data: self.src.slice(pos + 8, len)?,
        })
    }

    /// The first section tagged `magic`, if there is one.
    pub fn find(&self, magic: &[u8; 4]) -> Result<Option<B>> {
        for section in self.sections() {
            let section = section?;
            if &section.magic == magic {
                return Ok(Some(section.data));
            }
        }
        Ok(None)
    }

    /// The first section tagged `magic`, or an error.
    pub fn require(&self, magic: &[u8; 4]) -> Result<B> {
        self.find(magic)?
            .ok_or(Error::Invalid("a required section is missing"))
    }
}

/// Cuts a payload out of a section.
///
/// The stored size is sometimes wrong in real files: if it does not fit,
/// everything up to the end of the section is used.
pub fn payload<B: Bytes>(section: &B, offset: u64, size: u64) -> Result<B> {
    let rest = section.slice_from(offset)?;
    if size == 0 || size > rest.size() {
        Ok(rest)
    } else {
        rest.slice(0, size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two sections, "ONE " holding `ab` and "TWO " holding nothing, then padding.
    const FILE: &[u8] =
        b"TEST\xFF\xFE\x00\x01\x22\0\0\0\x10\0\x02\0ONE \x0A\0\0\0abTWO \x08\0\0\0\0\0";

    #[test]
    fn sections_by_order_and_tag() {
        let file = NitroFile::open(FILE, b"TEST").unwrap();
        assert_eq!((file.version(), file.sections().count()), (0x100, 2));
        assert_eq!(file.require(b"ONE ").unwrap(), b"ab");
        assert_eq!(file.find(b"TWO ").unwrap(), Some(&b""[..]));
        assert_eq!(file.find(b"SIX ").unwrap(), None);
        assert!(file.require(b"SIX ").is_err());
        assert!(NitroFile::open(FILE, b"NOPE").is_err());
    }

    #[test]
    fn a_section_that_does_not_fit_ends_the_list() {
        let file = NitroFile::open(&FILE[..0x19], b"TEST").unwrap();
        assert_eq!(file.sections().count(), 1);
        assert!(file.find(b"TWO ").is_err());
    }

    #[test]
    fn payload_sizes_are_corrected() {
        let section = &b"headdata"[..];
        assert_eq!(payload(&section, 4, 2).unwrap(), b"da");
        assert_eq!(payload(&section, 4, 99).unwrap(), b"data");
        assert!(payload(&section, 9, 1).is_err());
    }
}
