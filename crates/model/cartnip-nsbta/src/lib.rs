//! NSBTA, the DS texture animation.
//!
//! An [`Animation`] moves the texture coordinates of some materials of a model over its frames, to
//! scroll, spin or pulse a texture. Each [`Material`] in it has a scale, a rotation and a
//! translation of the texture, and each of them is a constant or follows a curve that is sampled
//! at a frame. The materials are found by name in the model (`cartnip_nsbmd::Material`).
//!
//! # What was checked, and what was not
//!
//! Files written by `tools/make_fixtures.py` were read by Nds4j (commit d6d1148), and the values
//! of every material match at every frame up to the last multiple of 4 (rotations at the frames
//! that are stored). The 470 NSBTA files found in the NARCs of Pokemon Black, HeartGold and
//! Platinum (187, 185 and 98), with 993 materials, match it too. A second reader, apicula (commit
//! 3d4e91e), reads only the translations of what it calls material animations, and reads them as
//! 1.10.5 numbers where Nds4j and we read 4.12: its numbers divided by 128 are ours in all 470
//! files. Damaged and cut files give errors, never panics, and the crate does not allocate.
//!
//! Not checked against anything independent: the frames after the last multiple of the step (the
//! values are stored one by one, and read so), the blending of two rotations, and steps above 1,
//! which no real file has. The bytes after the frame count in the header of an animation, and the
//! low 16 bits of the word that describes a curve, are not used.
//!
//! ```no_run
//! use cartnip_nsbta::NsbtaExt;
//!
//! let file = std::fs::read("water.nsbta").unwrap();
//! for animation in file.as_nsbta()?.animations()? {
//!     let animation = animation?;
//!     for material in animation.materials() {
//!         let material = material?;
//!         println!("{:?}: u {}", material.name, material.translation[0].at(0)?);
//!     }
//! }
//! # Ok::<(), cartnip_core::Error>(())
//! ```
#![no_std]

mod rotation;

pub use cartnip_nitro3d::{Curve, Name, Steps};
pub use rotation::Rotation;

use cartnip_core::{Bytes, Error, Format, Result};
use cartnip_nitro3d::{fx16, fx32, Dictionary, Nitro3d};

/// A texture animation file.
#[derive(Debug, Clone, Copy)]
pub struct Nsbta<B> {
    block: B,
}

impl<B: Bytes> Format<B> for Nsbta<B> {
    fn parse(src: B) -> Result<Self> {
        let file = Nitro3d::parse(src, b"BTA0")?;
        let block = file.find(b"SRT0")?.ok_or(Error::Invalid("no SRT0 block"))?;
        Dictionary::new(&block, 8)?;
        Ok(Nsbta { block })
    }
}

cartnip_core::probe_by_magic!(Nsbta, b"BTA0");

cartnip_core::ext_trait! {
    /// Adds [`as_nsbta`](NsbtaExt::as_nsbta) to any bytes.
    pub trait NsbtaExt {
        /// Interprets these bytes as a texture animation file.
        fn as_nsbta -> Nsbta;
    }
}

impl<B: Bytes> Nsbta<B> {
    /// The animations. Most files have one.
    pub fn animations(&self) -> Result<impl ExactSizeIterator<Item = Result<Animation<B>>> + '_> {
        let animations = Dictionary::new(&self.block, 8)?;
        Ok((0..animations.len()).map(move |i| {
            let at = animations.get(i)?.u32_at(0)?;
            Animation::new(animations.name(i)?, self.block.slice_from(at.into())?)
        }))
    }
}

/// What one animation does to the textures, frame by frame.
#[derive(Debug, Clone, Copy)]
pub struct Animation<B> {
    src: B,
    name: Name,
    frames: u16,
    materials: Dictionary<B>,
}

impl<B: Bytes> Animation<B> {
    fn new(name: Name, src: B) -> Result<Self> {
        src.expect_magic(0, b"M\0AT")
            .map_err(|_| Error::Invalid("animation signature"))?;
        Ok(Animation {
            name,
            frames: src.u16_at(4)?,
            materials: Dictionary::new(&src, 8)?,
            src,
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

    /// The materials it moves the texture of.
    pub fn materials(&self) -> impl ExactSizeIterator<Item = Result<Material<B>>> + '_ {
        (0..self.materials.len()).map(|i| {
            let (name, entry) = (self.materials.name(i)?, self.materials.get(i)?);
            Material::new(self, name, &entry)
        })
    }
}

/// How the texture coordinates of one material move: they are scaled, rotated and then
/// translated.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Material<B> {
    /// The name of the material it is for.
    pub name: Name,
    /// The scale along s and t.
    pub scale: [Curve<B>; 2],
    /// The rotation.
    pub rotation: Rotation<B>,
    /// The translation along s and t.
    pub translation: [Curve<B>; 2],
}

/// The word that describes a curve, and what the next word means: the value itself if it is a
/// constant, else where the values are.
const NARROW: u32 = 1 << 28;
const CONSTANT: u32 = 1 << 29;

impl<B: Bytes> Material<B> {
    fn new(animation: &Animation<B>, name: Name, entry: &B) -> Result<Self> {
        let curve = |i: u64| {
            let (info, value) = (entry.u32_at(i * 8)?, entry.u32_at(i * 8 + 4)?);
            let narrow = info & NARROW != 0;
            if info & CONSTANT != 0 {
                let number = if narrow {
                    fx16(value as u16)
                } else {
                    fx32(value)
                };
                return Ok(Curve::constant(number));
            }
            let steps = Steps::from_code(animation.frames, info >> 30)?;
            Curve::samples(&animation.src, value.into(), steps, narrow, false)
        };
        Ok(Material {
            name,
            scale: [curve(0)?, curve(1)?],
            rotation: Rotation::new(animation, entry.u32_at(16)?, entry.u32_at(20)?)?,
            translation: [curve(3)?, curve(4)?],
        })
    }
}
