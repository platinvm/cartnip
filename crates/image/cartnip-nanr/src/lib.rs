//! NANR (`RNAN`), the DS cell animation file: sequences of frames, each of which shows a cell of
//! an [NCER](https://docs.rs/cartnip-ncer) for some time, and for some kinds moves, turns or scales it.
//!
//! Usually compressed inside a ROM; decompress it first. The file is a `KNBA` section (the animations,
//! their frames and a pool of what each frame shows), usually followed by `LBAL` (a name for each
//! animation) and `TXEU` (one number that no file of the games tried uses in any way). Which NCER an
//! animation belongs to is not in the file, so a cell number is not checked against any.
//!
//! Compared with Nds4j (`CellAnimation`, Java) on fixtures written by our own script, and on every NANR
//! in three DS ROMs (see the pull request for the counts). Not compared with anything independent: the
//! play modes 3 and 4 (the SDK names them reverse and reverse loop; no file or reader has them), the
//! second half of the type word (1 in every file; the SDK uses it to tell cell animations from
//! multi-cell ones), the two words at 0x28 of `KNBA` (a pointer for some files, zero in others), and the
//! marker after each duration (0xBEEF in every file; it is not checked). Nds4j reads an `index` result as
//! 4 bytes long, but in the real files results are 2 bytes apart and the last one ends the pool, which
//! is how they are read here. Damaged and cut files give errors, and nothing is allocated for them. Names of
//! 4096 bytes or more are refused.
#![no_std]

use cartnip_core::{le, until_zero, Bytes, Error, Format, Result};
use cartnip_nitro::NitroFile;

/// What each frame of an animation has besides its cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Element {
    /// The cell only.
    Index,
    /// The cell, turned, scaled and moved.
    Srt,
    /// The cell, moved.
    Translation,
}

impl Element {
    /// The bytes of the result of one frame in the pool.
    fn size(self) -> u64 {
        match self {
            Element::Index => 2,
            Element::Translation => 8,
            Element::Srt => 16,
        }
    }
}

/// How an animation plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PlayMode {
    /// Once, forwards (1).
    Forward,
    /// Forwards, from the loop start again at the end (2).
    ForwardLoop,
    /// Once, backwards (3).
    Reverse,
    /// Backwards, again at the end (4).
    ReverseLoop,
}

/// Animations of cells.
#[derive(Debug, Clone, Copy)]
pub struct Nanr<B> {
    animations: B,
    frames: B,
    pool: B,
    /// The offsets and the names of `LBAL`, if the file has them.
    labels: Option<B>,
    count: u16,
}

impl<B: Bytes> Format<B> for Nanr<B> {
    fn parse(src: B) -> Result<Self> {
        let file = NitroFile::parse(src, b"RNAN")?;
        let mut sections = file.sections();
        let bank = sections.next().ok_or(Error::Invalid("no KNBA section"))??;
        if &bank.magic != b"KNBA" {
            return Err(Error::Invalid("first section"));
        }
        let bank = bank.whole()?;
        let head: [u8; 0x10] = bank.array_at(0)?;
        let (count, frames) = (le::u16(&head, 0), le::u16(&head, 2));
        // The tables start after the header and the two words after it.
        let at = |i: usize| -> Result<u64> {
            let at = u64::from(le::u32(&head, i));
            if at < 0x18 {
                return Err(Error::Invalid("table offset"));
            }
            Ok(at)
        };
        let (animations, frame_table, pool) = (at(4)?, at(8)?, at(12)?);
        let labels = match file.find_section(b"LBAL")? {
            Some(section) => {
                let labels = section.whole()?;
                // An offset for each animation.
                labels.slice(0, u64::from(count) * 4)?;
                Some(labels)
            }
            None => None,
        };
        Ok(Nanr {
            animations: bank.slice(animations, u64::from(count) * 16)?,
            frames: bank.slice(frame_table, u64::from(frames) * 8)?,
            pool: bank.slice_from(pool)?,
            labels,
            count,
        })
    }
}

cartnip_core::probe_by_magic!(Nanr, b"RNAN");

impl<B: Bytes> Nanr<B> {
    /// Number of animations.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count.into()
    }

    /// Whether there are no animations.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// One animation.
    pub fn get(&self, index: usize) -> Result<Animation<B>> {
        if index >= self.len() {
            return Err(Error::Invalid("no such animation"));
        }
        let raw: [u8; 16] = self.animations.array_at(index as u64 * 16)?;
        let kind = le::u32(&raw, 4);
        let element = match kind & 0xFFFF {
            0 => Element::Index,
            1 => Element::Srt,
            2 => Element::Translation,
            _ => return Err(Error::Invalid("element kind")),
        };
        let mode = match le::u32(&raw, 8) {
            1 => PlayMode::Forward,
            2 => PlayMode::ForwardLoop,
            3 => PlayMode::Reverse,
            4 => PlayMode::ReverseLoop,
            _ => return Err(Error::Invalid("play mode")),
        };
        let frames = u64::from(le::u16(&raw, 0));
        let loop_start = le::u16(&raw, 2);
        if frames != 0 && u64::from(loop_start) >= frames {
            return Err(Error::Invalid("loop start"));
        }
        Ok(Animation {
            frames: self
                .frames
                .slice(u64::from(le::u32(&raw, 12)), frames * 8)?,
            pool: self.pool.clone(),
            element,
            mode,
            flags: (kind >> 16) as u16,
            loop_start,
        })
    }

    /// The name of an animation, or `None` if the file has no names. It ends at the first zero byte.
    pub fn name(&self, index: usize) -> Result<Option<B>> {
        let Some(labels) = &self.labels else {
            return Ok(None);
        };
        if index >= self.len() {
            return Err(Error::Invalid("no such animation"));
        }
        let start = u64::from(labels.u32_at(index as u64 * 4)?) + u64::from(self.count) * 4;
        let rest = labels.slice_from(start)?;
        // The last name may end with the section instead of a zero.
        Ok(Some(until_zero(&rest)?.unwrap_or(rest)))
    }
}

/// A sequence of frames.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Animation<B> {
    frames: B,
    pool: B,
    /// What each frame has besides its cell.
    pub element: Element,
    /// How it plays.
    pub mode: PlayMode,
    /// The upper half of the type word: 1 in every file tried.
    pub flags: u16,
    /// The frame a loop starts again at.
    pub loop_start: u16,
}

impl<B: Bytes> Animation<B> {
    /// Number of frames.
    #[must_use]
    pub fn len(&self) -> usize {
        (self.frames.size() / 8) as usize
    }

    /// Whether there are no frames.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.size() == 0
    }

    /// The frames in order.
    pub fn frames(&self) -> impl Iterator<Item = Result<Frame>> + '_ {
        (0..self.len()).map(|i| self.get(i))
    }

    /// One frame.
    pub fn get(&self, index: usize) -> Result<Frame> {
        let raw: [u8; 8] = self.frames.array_at(index as u64 * 8)?;
        let result = self
            .pool
            .slice(le::u32(&raw, 0).into(), self.element.size())?;
        let s16 = |at: u64| result.u16_at(at).map(|v| v as i16);
        let mut frame = Frame {
            duration: le::u16(&raw, 4),
            cell: result.u16_at(0)?,
            translation: None,
            rotation: None,
            scale: None,
        };
        match self.element {
            Element::Index => {}
            Element::Translation => frame.translation = Some((s16(4)?, s16(6)?)),
            Element::Srt => {
                frame.rotation = Some(s16(2)?);
                frame.scale = Some((result.u32_at(4)? as i32, result.u32_at(8)? as i32));
                frame.translation = Some((s16(12)?, s16(14)?));
            }
        }
        Ok(frame)
    }
}

/// One step of an animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Frame {
    /// How many display frames it lasts.
    pub duration: u16,
    /// The number of the cell, in the NCER the animation goes with.
    pub cell: u16,
    /// Where the cell is moved, for the kinds that have it.
    pub translation: Option<(i16, i16)>,
    /// The angle, 0x10000 being a whole turn, for `Srt`.
    pub rotation: Option<i16>,
    /// The horizontal and vertical scale, with 12 bits after the point (0x1000 is 1), for `Srt`.
    pub scale: Option<(i32, i32)>,
}

cartnip_core::ext_trait! {
    /// Adds [`as_nanr`](NanrExt::as_nanr) to any bytes.
    pub trait NanrExt {
        /// Interprets these bytes as cell animations.
        fn as_nanr -> Nanr;
    }
}
