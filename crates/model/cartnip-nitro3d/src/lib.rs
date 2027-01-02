//! What the DS's 3D files (NSBMD, NSBTX and the animations) have in common.
//!
//! * [`Nitro3d`]: a signature and a list of tagged blocks.
//! * [`Dictionary`]: a named list of fixed-size entries, used everywhere inside blocks.
//! * [`Steps`] and [`Curve`]: how the animation files store a number that changes over time.
//!
//! # What was checked, and what was not
//!
//! An NSBTX written by ndspy 4.2.0, which also read it back, was read here: the header, the block
//! list and both dictionaries (texture and palette names, and the entry sizes) agree with what
//! ndspy returned, and every byte of it damaged and every length cut gives an error or a result,
//! never a panic. The fixed-point conversions are checked with values worked out by hand. Read only,
//! the headers and blocks of the 2,995 NSBMD files of Pokemon Black, HeartGold and Platinum are
//! read through `cartnip-nsbmd` without an error; they were not compared with anything. Not
//! checked here: the entry sizes of dictionaries other than those of textures and palettes. The
//! animation crates check the dictionaries of their own files, and [`Steps`] with them.
#![no_std]

mod curve;

pub use curve::Curve;

use cartnip_core::{le, Bytes, Error, Result};
use core::fmt;

/// A file made of a 16-byte header, a table of offsets and tagged blocks.
#[derive(Debug, Clone, Copy)]
pub struct Nitro3d<B> {
    src: B,
    count: u16,
}

/// A tagged part of a [`Nitro3d`] file.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Block<B> {
    /// The tag, such as `MDL0` or `TEX0`.
    pub magic: [u8; 4],
    /// The whole block, tag and size included: offsets inside it count from its start.
    pub data: B,
}

/// Adds [`as_nitro3d`](Nitro3dExt::as_nitro3d) to any bytes.
pub trait Nitro3dExt: Bytes {
    /// Interprets these bytes as a [`Nitro3d`] file with the signature `magic`.
    #[allow(clippy::wrong_self_convention)]
    fn as_nitro3d(self, magic: &[u8; 4]) -> Result<Nitro3d<Self>> {
        Nitro3d::parse(self, magic)
    }
}

impl<B: Bytes> Nitro3dExt for B {}

impl<B: Bytes> Nitro3d<B> {
    /// Reads the header, requiring the signature `magic`.
    ///
    /// This is `parse` with an argument: the signature differs between formats, so it cannot
    /// be a [`Format`](cartnip_core::Format). [`Nitro3dExt::as_nitro3d`] is the same on any bytes.
    pub fn parse(src: B, magic: &[u8; 4]) -> Result<Self> {
        src.expect_magic(0, magic)?;
        let count = src.u16_at(14)?;
        Ok(Nitro3d { src, count })
    }

    /// All blocks, in order.
    pub fn blocks(&self) -> impl Iterator<Item = Result<Block<B>>> + '_ {
        (0..u64::from(self.count)).map(|i| {
            let at = u64::from(self.src.u32_at(16 + 4 * i)?);
            let head: [u8; 8] = self.src.array_at(at)?;
            let data = self.src.slice(at, le::u32(&head, 4).into())?;
            Ok(Block {
                magic: le::array(&head, 0),
                data,
            })
        })
    }

    /// The first block tagged `magic`, if there is one.
    pub fn find(&self, magic: &[u8; 4]) -> Result<Option<B>> {
        for block in self.blocks() {
            let block = block?;
            if &block.magic == magic {
                return Ok(Some(block.data));
            }
        }
        Ok(None)
    }
}

/// The name of a dictionary entry, up to 16 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Name([u8; 16]);

impl Name {
    /// A name from its 16 bytes, as a file stores it, padded with zeros.
    #[must_use]
    pub fn new(bytes: [u8; 16]) -> Self {
        Name(bytes)
    }

    /// The name without its zero padding.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        cartnip_core::trim_zero(&self.0)
    }

    /// The name as text, if it is valid UTF-8.
    #[must_use]
    pub fn to_str(&self) -> Option<&str> {
        core::str::from_utf8(self.as_bytes()).ok()
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"{}\"", self.as_bytes().escape_ascii())
    }
}

/// A named list of fixed-size entries.
///
/// Files also store a search tree for looking names up. It is ignored: lists have at most 255
/// entries, so scanning them is quick.
#[derive(Debug, Clone, Copy)]
pub struct Dictionary<B> {
    entries: B,
    names: B,
    count: u8,
    entry_size: u16,
}

impl<B: Bytes> Dictionary<B> {
    /// Reads the dictionary at `at` in `block`.
    pub fn new(block: &B, at: u64) -> Result<Self> {
        let src = block.slice_from(at)?;
        let count = src.u8_at(1)?;
        let start = u64::from(src.u16_at(6)?);
        let (entry_size, names) = (src.u16_at(start)?, src.u16_at(start + 2)?);
        Ok(Dictionary {
            entries: src.slice(start + 4, u64::from(count) * u64::from(entry_size))?,
            names: src.slice(start + u64::from(names), u64::from(count) * 16)?,
            count,
            entry_size,
        })
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.count.into()
    }

    /// Whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// An entry's data.
    pub fn get(&self, index: usize) -> Result<B> {
        let size = u64::from(self.entry_size);
        if index >= self.len() {
            return Err(Error::Invalid("no such dictionary entry"));
        }
        self.entries.slice(index as u64 * size, size)
    }

    /// An entry's name.
    pub fn name(&self, index: usize) -> Result<Name> {
        self.names
            .array_at((index as u64).saturating_mul(16))
            .map(Name)
    }

    /// Every entry, with its name.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = Result<(Name, B)>> + '_ {
        (0..self.len()).map(|i| Ok((self.name(i)?, self.get(i)?)))
    }

    /// The index of the first entry with this name.
    pub fn find(&self, name: &[u8]) -> Result<Option<usize>> {
        for index in 0..self.len() {
            if self.name(index)?.as_bytes() == name {
                return Ok(Some(index));
            }
        }
        Ok(None)
    }
}

/// How an animation curve stores its values over `frames` frames.
///
/// A curve keeps one value every `step` frames (1, 2 or 4; files can say 8, which none has and is
/// refused) up to the last multiple of `step` below
/// `frames`, then one value for every frame after it, so the last frame is exact. The values in
/// between are a straight line from one stored value to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Steps {
    frames: u16,
    step: u8,
}

impl Steps {
    /// A curve over `frames` frames that keeps a value every `step` frames, which is 1, 2 or 4.
    ///
    /// # Errors
    /// [`Error::Unsupported`] for a step of 8, which the format has a code for and no file uses;
    /// [`Error::Invalid`] for any other step.
    pub fn new(frames: u16, step: u8) -> Result<Self> {
        match step {
            1 | 2 | 4 => Ok(Steps { frames, step }),
            8 => Err(Error::Unsupported("step of 8 frames")),
            _ => Err(Error::Invalid("step")),
        }
    }

    /// Like [`new`](Self::new), with the step as files store it: 0, 1, 2 and 3 for steps of 1, 2, 4
    /// and 8.
    ///
    /// # Errors
    /// As [`new`](Self::new); `Invalid` for a code over 3.
    pub fn from_code(frames: u16, code: u32) -> Result<Self> {
        match u8::try_from(code).ok().filter(|&c| c < 4) {
            Some(code) => Steps::new(frames, 1 << code),
            None => Err(Error::Invalid("step code")),
        }
    }

    /// The number of frames.
    #[must_use]
    pub fn frames(&self) -> u16 {
        self.frames
    }

    /// How many values are stored.
    #[must_use]
    pub fn count(&self) -> u32 {
        let (frames, step) = (u32::from(self.frames), u32::from(self.step));
        match frames {
            0 => 0,
            _ => (frames - 1) / step + 1 + (frames - 1) % step,
        }
    }

    /// Which stored values `frame` lies between and how far along: the index of the first, of the
    /// second, and the share of the second, from 0 to 1 (a frame past the end holds the last
    /// value). `None` if there are no frames.
    #[must_use]
    pub fn locate(&self, frame: u16) -> Option<(u32, u32, f32)> {
        let frame = u32::from(frame.min(self.frames.checked_sub(1)?));
        let step = u32::from(self.step);
        let last = (u32::from(self.frames) - 1) / step * step;
        if frame > last {
            let at = last / step + (frame - last);
            return Some((at, at, 0.0));
        }
        let (at, into) = (frame / step, frame % step);
        Some((at, at + u32::from(into != 0), into as f32 / step as f32))
    }
}

/// Converts a 20.12 fixed-point number.
#[must_use]
pub fn fx32(raw: u32) -> f32 {
    raw as i32 as f32 / 4096.0
}

/// Converts a 4.12 fixed-point number.
#[must_use]
pub fn fx16(raw: u16) -> f32 {
    f32::from(raw as i16) / 4096.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two entries, `a` = 1 and `bc` = 2, after 3 bytes of something else.
    const DICTIONARY: &[u8] = b"xyz\x00\x02\x34\x00\x08\x00\x08\x00\x04\x00\x0C\x00\
        \x01\x00\x00\x00\x02\x00\x00\x00a\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0bc\0\0\0\0\0\0\0\0\0\0\0\0\0\0";

    #[test]
    fn dictionaries() {
        let dictionary = Dictionary::new(&DICTIONARY, 3).unwrap();
        assert_eq!(dictionary.len(), 2);
        assert_eq!(dictionary.find(b"bc").unwrap(), Some(1));
        assert_eq!(dictionary.find(b"b").unwrap(), None);
        assert_eq!(dictionary.get(1).unwrap(), [2, 0, 0, 0]);
        assert!(dictionary.get(2).is_err() && dictionary.name(2).is_err());
        assert!(Dictionary::new(&&DICTIONARY[..40], 3).is_err());
    }

    #[test]
    fn blocks() {
        let file = &b"BTX0\xFF\xFE\x01\x00\x20\0\0\0\x10\0\x01\0\x14\0\0\0TEX0\x0A\0\0\0hi"[..];
        let file = Nitro3d::parse(file, b"BTX0").unwrap();
        assert_eq!(file.find(b"TEX0").unwrap(), Some(&b"TEX0\x0A\0\0\0hi"[..]));
        assert_eq!(file.find(b"MDL0").unwrap(), None);
        assert!(Nitro3d::parse(&b"BMD0"[..], b"BTX0").is_err());
    }

    #[test]
    fn the_extension_trait_is_parse_on_any_bytes() {
        let file = b"BTX0\xFF\xFE\x01\x00\x20\0\0\0\x10\0\x01\0\x14\0\0\0TEX0\x0A\0\0\0hi";
        assert!(file.as_nitro3d(b"BTX0").is_ok());
        assert!(file.as_nitro3d(b"BMD0").is_err());
    }

    #[test]
    fn steps_count_and_find_values() {
        let count = |frames, step| Steps::new(frames, step).unwrap().count();
        // Frames 0, 4, 8, then 9 and 10 one by one.
        assert_eq!((count(11, 4), count(9, 4), count(12, 4)), (5, 3, 6));
        assert_eq!((count(1, 4), count(0, 2), count(7, 1)), (1, 0, 7));
        assert_eq!((count(u16::MAX, 1), count(u16::MAX, 2)), (65_535, 32_768));
        let steps = Steps::new(11, 4).unwrap();
        assert_eq!(steps.locate(0), Some((0, 0, 0.0)));
        assert_eq!(steps.locate(6), Some((1, 2, 0.5)));
        assert_eq!(steps.locate(8), Some((2, 2, 0.0)));
        assert_eq!(steps.locate(9), Some((3, 3, 0.0)));
        assert_eq!(steps.locate(10), Some((4, 4, 0.0)));
        assert_eq!(steps.locate(500), Some((4, 4, 0.0)));
        assert_eq!(Steps::new(0, 1).unwrap().locate(0), None);
        assert!(matches!(Steps::new(5, 3), Err(Error::Invalid(_))));
        assert!(matches!(Steps::new(5, 0), Err(Error::Invalid(_))));
        assert!(matches!(Steps::new(5, 8), Err(Error::Unsupported(_))));
        assert_eq!(Steps::from_code(9, 2).unwrap(), Steps::new(9, 4).unwrap());
        assert!(matches!(Steps::from_code(9, 3), Err(Error::Unsupported(_))));
        assert!(matches!(Steps::from_code(9, 99), Err(Error::Invalid(_))));
    }

    #[test]
    fn fixed_point() {
        assert_eq!((fx32(0xFFFF_F800), fx16(0x1800)), (-0.5, 1.5));
    }
}
