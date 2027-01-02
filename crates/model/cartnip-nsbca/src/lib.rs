//! NSBCA, the DS joint animation.
//!
//! An [`Animation`] has one [`Track`] for each node of a model's skeleton that it moves. A track
//! has a translation, a rotation and a scale, and each of them is left out ([`Channel::Identity`]),
//! left as the model has it ([`Channel::Bind`]) or animated ([`Channel::Animated`]) by a [`Curve`]
//! or a [`Rotation`], which is sampled at a frame.
//!
//! The numbers are those of the file: they replace the translation, rotation and scale of
//! `cartnip_nsbmd::Node`, and the nodes are numbered as in the model.
//!
//! # What was checked, and what was not
//!
//! Files written by `tools/make_fixtures.py` were read by Nds4j (commit d6d1148), and the values
//! of every track match at every frame up to the last multiple of 4. The 728 NSBCA files found in
//! the NARCs of Pokemon Black, HeartGold and Platinum (258, 287 and 183) match it too, in 4,735
//! tracks, and 717 of them match a second reader, apicula (commit 3d4e91e). The other 11 have
//! more than 4,095 frames or a step above 1, and there apicula differs from Nds4j and from this
//! crate (which agree); nothing independent says which of them is right. Damaged and cut files
//! give errors, never panics, and the crate does not allocate.
//!
//! Not checked against anything independent: the frames after the last multiple of the step,
//! where the values are stored one by one (Nds4j blends them as if they were not); the blending
//! of two rotations, entry by entry, as both readers do it but perhaps not as the game does; a
//! part that is [`Channel::Bind`], which none of those files has, and which means what Nds4j says.
//! The fields of a curve that say where it starts and ends are not used (a step of 8 frames,
//! which no file has, is refused).
//!
//! ```no_run
//! use cartnip_nsbca::NsbcaExt;
//!
//! let file = std::fs::read("walk.nsbca").unwrap();
//! for animation in file.as_nsbca()?.animations()? {
//!     let animation = animation?;
//!     println!("{:?}: {} frames", animation.name(), animation.frames());
//! }
//! # Ok::<(), cartnip_core::Error>(())
//! ```
#![no_std]

mod curve;

pub use cartnip_nitro3d::{Curve, Name, Steps};
pub use curve::Rotation;

use cartnip_core::{Bytes, Error, Format, Result};
use cartnip_nitro3d::{fx32, Dictionary, Nitro3d};

/// A joint animation file.
#[derive(Debug, Clone, Copy)]
pub struct Nsbca<B> {
    joints: B,
}

impl<B: Bytes> Format<B> for Nsbca<B> {
    fn parse(src: B) -> Result<Self> {
        let file = Nitro3d::parse(src, b"BCA0")?;
        let joints = file.find(b"JNT0")?.ok_or(Error::Invalid("no JNT0 block"))?;
        Dictionary::new(&joints, 8)?;
        Ok(Nsbca { joints })
    }
}

cartnip_core::probe_by_magic!(Nsbca, b"BCA0");

cartnip_core::ext_trait! {
    /// Adds [`as_nsbca`](NsbcaExt::as_nsbca) to any bytes.
    pub trait NsbcaExt {
        /// Interprets these bytes as a joint animation file.
        fn as_nsbca -> Nsbca;
    }
}

impl<B: Bytes> Nsbca<B> {
    /// The animations. Most files have one.
    pub fn animations(&self) -> Result<impl ExactSizeIterator<Item = Result<Animation<B>>> + '_> {
        let animations = Dictionary::new(&self.joints, 8)?;
        Ok((0..animations.len()).map(move |i| {
            let at = animations.get(i)?.u32_at(0)?;
            Animation::new(animations.name(i)?, self.joints.slice_from(at.into())?)
        }))
    }
}

/// What one animation does to the skeleton, frame by frame.
#[derive(Debug, Clone, Copy)]
pub struct Animation<B> {
    src: B,
    name: Name,
    frames: u16,
    tracks: u16,
    /// Where the rotation matrices are stored, from the start of the animation.
    pivots: u32,
    bases: u32,
}

impl<B: Bytes> Animation<B> {
    fn new(name: Name, src: B) -> Result<Self> {
        src.expect_magic(0, b"J\0AC")
            .map_err(|_| Error::Invalid("animation signature"))?;
        let (frames, tracks) = (src.u16_at(4)?, src.u16_at(6)?);
        // The offsets of the tracks must all be there.
        src.slice(0x14, u64::from(tracks) * 2)?;
        let (pivots, bases) = (src.u32_at(0x0C)?, src.u32_at(0x10)?);
        Ok(Animation {
            src,
            name,
            frames,
            tracks,
            pivots,
            bases,
        })
    }

    /// Its name.
    #[must_use]
    pub fn name(&self) -> Name {
        self.name
    }

    /// How many frames it lasts.
    #[must_use]
    pub fn frames(&self) -> u16 {
        self.frames
    }

    /// The tracks, each moving one node.
    pub fn tracks(&self) -> impl ExactSizeIterator<Item = Result<Track<B>>> + '_ {
        (0..self.tracks).map(|i| {
            let at = self.src.u16_at(0x14 + 2 * u64::from(i))?;
            Track::new(self, self.src.slice_from(at.into())?)
        })
    }
}

/// What a part of a node's transform becomes.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Channel<T> {
    /// It is left out: no translation, no rotation, a scale of 1.
    Identity,
    /// It is not changed: the model's own value stays.
    Bind,
    /// It follows this.
    Animated(T),
}

/// How one node moves.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Track<B> {
    /// The node it moves, as numbered in the model.
    pub node: u8,
    /// Its translation, with the curves of x, y and z.
    pub translation: Channel<[Curve<B>; 3]>,
    /// Its rotation.
    pub rotation: Channel<Rotation<B>>,
    /// Its scale, with the curves of x, y and z.
    pub scale: Channel<[Curve<B>; 3]>,
}

/// Which parts a track animates, as a word of flags: a part is either left out or kept (two bits), and
/// a curve may be a constant (one bit each, three for a translation or a scale).
#[derive(Clone, Copy)]
struct Flags(u16);

impl Flags {
    fn bit(self, bit: u16) -> bool {
        self.0 >> bit & 1 != 0
    }

    /// Whether the part starting at `bit` is left out, kept as it is, or animated.
    fn part(self, bit: u16) -> Option<bool> {
        match (self.bit(bit), self.bit(bit + 1)) {
            (true, _) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    }
}

/// Reads the three curves of a translation or a scale, which start at `first` in the flags.
fn curves<B: Bytes>(
    animation: &Animation<B>,
    src: &B,
    at: &mut u64,
    flags: Flags,
    (first, scale): (u16, bool),
) -> Result<[Curve<B>; 3]> {
    let mut curve = |i| {
        let constant = flags.bit(first + i);
        let here = *at;
        // A constant is a number, and for a scale also its inverse, which is not used.
        *at += if constant {
            4 + 4 * u64::from(scale)
        } else {
            8
        };
        read_curve(animation, src, here, constant, scale)
    };
    Ok([curve(0)?, curve(1)?, curve(2)?])
}

/// The curve described at `at` in a track, which is a constant if `constant`. A step in the top two
/// bits of the word says how it is stored, and a bit below them if its values are 16 bits wide. The rest
/// of the word says where the curve starts and ends and is not used.
fn read_curve<B: Bytes>(
    animation: &Animation<B>,
    track: &B,
    at: u64,
    constant: bool,
    scale: bool,
) -> Result<Curve<B>> {
    if constant {
        return Ok(Curve::constant(fx32(track.u32_at(at)?)));
    }
    let (info, offset) = (track.u32_at(at)?, track.u32_at(at + 4)?);
    let steps = Steps::from_code(animation.frames, info >> 30)?;
    Curve::samples(
        &animation.src,
        offset.into(),
        steps,
        info & 1 << 29 != 0,
        scale,
    )
}

impl<B: Bytes> Track<B> {
    fn new(animation: &Animation<B>, src: B) -> Result<Self> {
        let flags = Flags(src.u16_at(0)?);
        let mut track = Track {
            node: src.u8_at(3)?,
            translation: Channel::Identity,
            rotation: Channel::Identity,
            scale: Channel::Identity,
        };
        if flags.bit(0) {
            return Ok(track);
        }
        // What each part needs follows the header, in this order.
        let mut at = 4;
        track.translation = match flags.part(1) {
            Some(true) => Channel::Identity,
            Some(false) => Channel::Bind,
            None => Channel::Animated(curves(animation, &src, &mut at, flags, (3, false))?),
        };
        track.rotation = match flags.part(6) {
            Some(true) => Channel::Identity,
            Some(false) => Channel::Bind,
            None => {
                let constant = flags.bit(8);
                let here = at;
                at += if constant { 4 } else { 8 };
                Channel::Animated(Rotation::new(animation, &src, here, constant)?)
            }
        };
        track.scale = match flags.part(9) {
            Some(true) => Channel::Identity,
            Some(false) => Channel::Bind,
            None => Channel::Animated(curves(animation, &src, &mut at, flags, (11, true))?),
        };
        Ok(track)
    }
}
