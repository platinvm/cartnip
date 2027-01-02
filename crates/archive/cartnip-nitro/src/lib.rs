//! The container most DS files share: a signature, a version and a list of tagged sections.
//!
//! NARC, NCLR, NCGR, NSCR, NCER and others start this way.
//!
//! Compared with ndspy 4.2.0 on a NARC it wrote, and every byte of it was damaged and every
//! length cut. Not checked: the byte order mark and the file size field (a size that cannot be
//! right is ignored), and files with other header sizes than 16 are refused.
//!
//! # A last section that is longer than the file
//!
//! Tried read only on the ROMs of Pokemon Black, HeartGold and Platinum (none are kept here):
//! 3,341 of the 9,324 NCGRs of Black (version 0x0101) have one section, `RAHC`, whose stored size
//! (such as 0x2020) is larger than the whole file, and a file size field that is too big too,
//! although the pixels they declare are all there. The tool that wrote them left out the
//! padding, or part of it, and not the sizes. A reader that refuses them loses a third of the
//! graphics of a game.
//!
//! The rule: if the *last* section the header announces goes past the end of the file, it is cut
//! to the end of the file, and [`Section::truncated`] says so. Nothing else is relaxed: a section
//! that is not the last must fit, as must the 8 bytes of any section header, a size below 8 is
//! refused, and a section that starts outside the file is an error. A cut file therefore still
//! reads, but it is told apart, and [`Section::payload`] refuses a payload whose declared size
//! does not fit in a truncated section. The Black files were not compared with a second reader
//! (ndspy has no reader for them); the rule rests on the files themselves.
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
#[non_exhaustive]
pub struct Section<B> {
    /// The tag as stored. Most DS formats store it reversed: the `PLTT` section reads `TTLP`.
    pub magic: [u8; 4],
    /// The contents, without the 8-byte section header.
    pub data: B,
    /// The stored size ran past the end of the file, and `data` ends there instead. Only the last
    /// section can be truncated, see the crate documentation.
    pub truncated: bool,
}

impl<B: Bytes> Section<B> {
    /// The contents, if the section is whole. For formats that need everything the section
    /// says it has, such as the offsets in an archive or a table of cells: a truncated section
    /// is an error for them, not a shorter one.
    pub fn whole(&self) -> Result<B> {
        if self.truncated {
            return Err(Error::Invalid("section is cut by the end of the file"));
        }
        Ok(self.data.clone())
    }

    /// Cuts a payload of `size` bytes out of the contents, from `offset` on. See [`payload`].
    ///
    /// A section that is not truncated corrects a size that does not fit, as [`payload`] does.
    /// A truncated one refuses it: the bytes are missing, not the size wrong.
    pub fn payload(&self, offset: u64, size: u64) -> Result<B> {
        let rest = self.data.slice_from(offset)?;
        if self.truncated && size > rest.size() {
            return Err(Error::OutOfBounds {
                offset,
                len: size,
                size: self.data.size(),
            });
        }
        payload(&self.data, offset, size)
    }
}

impl<B: Bytes> NitroFile<B> {
    /// Reads the header, requiring the signature `magic` (as stored, so often reversed).
    ///
    /// This is `parse` with an argument: the signature differs between formats, so it cannot
    /// be a [`Format`](cartnip_core::Format). [`NitroFileExt::as_nitro_file`] is the same on any bytes.
    pub fn parse(src: B, magic: &[u8; 4]) -> Result<Self> {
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
            let section = self.section_at(pos, left == 0);
            match &section {
                Ok(section) => pos += section.data.size() + 8,
                Err(_) => left = 0,
            }
            Some(section)
        })
    }

    fn section_at(&self, pos: u64, last: bool) -> Result<Section<B>> {
        let header: [u8; 8] = self.src.array_at(pos)?;
        let size = u64::from(le::u32(&header, 4));
        let len = size.checked_sub(8).ok_or(Error::Invalid("section size"))?;
        let rest = self.src.size() - (pos + 8); // the header was read, so this cannot wrap
        let truncated = last && len > rest;
        Ok(Section {
            magic: le::array(&header, 0),
            data: self
                .src
                .slice(pos + 8, if truncated { rest } else { len })?,
            truncated,
        })
    }

    /// The first section tagged `magic`, if there is one.
    pub fn find_section(&self, magic: &[u8; 4]) -> Result<Option<Section<B>>> {
        for section in self.sections() {
            let section = section?;
            if &section.magic == magic {
                return Ok(Some(section));
            }
        }
        Ok(None)
    }

    /// The first section tagged `magic`, or an error.
    pub fn require_section(&self, magic: &[u8; 4]) -> Result<Section<B>> {
        self.find_section(magic)?
            .ok_or(Error::Invalid("a required section is missing"))
    }

    /// Like [`require`](Self::require), but a truncated section is an error.
    pub fn require_whole(&self, magic: &[u8; 4]) -> Result<B> {
        self.require_section(magic)?.whole()
    }

    /// The contents of the first section tagged `magic`, if there is one.
    pub fn find(&self, magic: &[u8; 4]) -> Result<Option<B>> {
        Ok(self.find_section(magic)?.map(|section| section.data))
    }

    /// The contents of the first section tagged `magic`, or an error.
    pub fn require(&self, magic: &[u8; 4]) -> Result<B> {
        Ok(self.require_section(magic)?.data)
    }
}

/// Adds [`as_nitro_file`](NitroFileExt::as_nitro_file) to any bytes.
pub trait NitroFileExt: Bytes {
    /// Interprets these bytes as a [`NitroFile`] with the signature `magic`.
    #[allow(clippy::wrong_self_convention)]
    fn as_nitro_file(self, magic: &[u8; 4]) -> Result<NitroFile<Self>> {
        NitroFile::parse(self, magic)
    }
}

impl<B: Bytes> NitroFileExt for B {}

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
        let file = NitroFile::parse(FILE, b"TEST").unwrap();
        assert_eq!((file.version(), file.sections().count()), (0x100, 2));
        assert_eq!(file.require(b"ONE ").unwrap(), b"ab");
        assert_eq!(file.find(b"TWO ").unwrap(), Some(&b""[..]));
        assert_eq!(file.find(b"SIX ").unwrap(), None);
        assert!(file.require(b"SIX ").is_err());
        assert!(NitroFile::parse(FILE, b"NOPE").is_err());
    }

    #[test]
    fn the_extension_trait_is_parse_on_any_bytes() {
        assert_eq!(FILE.as_nitro_file(b"TEST").unwrap().version(), 0x100);
        assert!(FILE.as_nitro_file(b"NOPE").is_err());
    }

    #[test]
    fn a_section_that_does_not_fit_ends_the_list() {
        let file = NitroFile::parse(&FILE[..0x19], b"TEST").unwrap();
        assert_eq!(file.sections().count(), 1);
        assert!(file.find(b"TWO ").is_err());
    }

    #[test]
    fn a_last_section_that_is_too_long_is_cut_to_the_file() {
        // ONE claims 0x20 bytes, 4 are there. It is the only section announced.
        let file = b"TEST\xFF\xFE\x00\x01\x30\0\0\0\x10\0\x01\0ONE \x20\0\0\0abcd";
        let section = NitroFile::parse(&file[..], b"TEST")
            .unwrap()
            .require_section(b"ONE ")
            .unwrap();
        assert_eq!((section.data, section.truncated), (&b"abcd"[..], true));
        // The declared payload must be there: a cut file is not a file with a wrong size.
        assert_eq!(section.payload(0, 4).unwrap(), b"abcd");
        assert_eq!(section.payload(2, 0).unwrap(), b"cd");
        assert!(section.payload(0, 5).is_err());
        assert!(section.whole().is_err());
        // A whole section corrects a size that does not fit, as `payload` does.
        let whole = NitroFile::parse(FILE, b"TEST")
            .unwrap()
            .require_section(b"ONE ")
            .unwrap();
        assert!(!whole.truncated);
        assert_eq!(whole.whole().unwrap(), b"ab");
        assert_eq!(whole.payload(0, 9).unwrap(), b"ab");
    }

    #[test]
    fn only_the_last_section_is_forgiven() {
        let mut file = b"TEST\xFF\xFE\x00\x01\x30\0\0\0\x10\0\x02\0ONE \x20\0\0\0abcd".to_vec();
        // Another section is announced after it: the size cannot be right.
        let parsed = NitroFile::parse(&file[..], b"TEST").unwrap();
        assert!(parsed.sections().next().unwrap().is_err());
        // A header that is cut is an error, and one at the very end has no contents.
        file[14] = 1;
        file.truncate(0x14);
        assert!(NitroFile::parse(&file[..], b"TEST")
            .unwrap()
            .sections()
            .next()
            .unwrap()
            .is_err());
        file.extend_from_slice(&[0x20, 0, 0, 0]);
        let parsed = NitroFile::parse(&file[..], b"TEST").unwrap();
        let section = parsed.require_section(b"ONE ").unwrap();
        assert!(section.truncated && section.data.is_empty());
        // A size below the 8 bytes of the header is refused even in the last section.
        file[0x14] = 7;
        assert!(NitroFile::parse(&file[..], b"TEST")
            .unwrap()
            .sections()
            .next()
            .unwrap()
            .is_err());
    }

    #[test]
    fn payload_sizes_are_corrected() {
        let section = &b"headdata"[..];
        assert_eq!(payload(&section, 4, 2).unwrap(), b"da");
        assert_eq!(payload(&section, 4, 99).unwrap(), b"data");
        assert!(payload(&section, 9, 1).is_err());
    }
}
