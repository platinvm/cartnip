//! NSBTP, the DS texture pattern animation.
//!
//! An [`Animation`] swaps the texture and the palette of some materials of a model over its
//! frames, like the pages of a flip book. Each [`Material`] in it has keyframes that say from which
//! frame on it shows which texture and palette. They are numbers: what they stand for is in the
//! lists of names of the animation, which the model or an NSBTX file gives textures for.
//!
//! # What was checked, and what was not
//!
//! Files written by `tools/make_fixtures.py` were read by Nds4j (commit d6d1148): the names and
//! the keyframes of every material match, and so does what each one shows at every frame. The 373
//! NSBTP files found in the NARCs of Pokemon Black, HeartGold and Platinum (112, 189 and 72), with
//! 695 materials and 8,933 keyframes, match it too, and apicula (commit 3d4e91e) reads the same keyframes from them.
//! Damaged and cut files give errors, never panics, and the crate does not allocate.
//!
//! Not checked against anything independent: what a keyframe that names no texture or palette
//! means (there is none in those files, and the name lookup then fails), several keyframes at
//! one frame, and keyframes that are not in order of their frames (which none of the files has,
//! and [`Material::at`] reads as Nds4j does). The flags of a material (0 in every file), the
//! share of frames with a keyframe, which is stored too (it is what the count says, in every file),
//! and the bytes after the animation's frame count that are not named are not used.
//!
//! ```no_run
//! use cartnip_nsbtp::NsbtpExt;
//!
//! let file = std::fs::read("eyes.nsbtp").unwrap();
//! for animation in file.as_nsbtp()?.animations()? {
//!     let animation = animation?;
//!     for material in animation.materials() {
//!         let material = material?;
//!         if let Some(key) = material.at(0)? {
//!             println!("{:?}: {:?}", material.name, animation.texture_name(key.texture)?);
//!         }
//!     }
//! }
//! # Ok::<(), cartnip_core::Error>(())
//! ```
#![no_std]

pub use cartnip_nitro3d::Name;

use cartnip_core::{Bytes, Error, Format, Result};
use cartnip_nitro3d::{Dictionary, Nitro3d};

/// A texture pattern animation file.
#[derive(Debug, Clone, Copy)]
pub struct Nsbtp<B> {
    block: B,
}

impl<B: Bytes> Format<B> for Nsbtp<B> {
    fn parse(src: B) -> Result<Self> {
        let file = Nitro3d::parse(src, b"BTP0")?;
        let block = file.find(b"PAT0")?.ok_or(Error::Invalid("no PAT0 block"))?;
        Dictionary::new(&block, 8)?;
        Ok(Nsbtp { block })
    }
}

cartnip_core::probe_by_magic!(Nsbtp, b"BTP0");

cartnip_core::ext_trait! {
    /// Adds [`as_nsbtp`](NsbtpExt::as_nsbtp) to any bytes.
    pub trait NsbtpExt {
        /// Interprets these bytes as a texture pattern animation file.
        fn as_nsbtp -> Nsbtp;
    }
}

impl<B: Bytes> Nsbtp<B> {
    /// The animations. Most files have one.
    pub fn animations(&self) -> Result<impl ExactSizeIterator<Item = Result<Animation<B>>> + '_> {
        let animations = Dictionary::new(&self.block, 8)?;
        Ok((0..animations.len()).map(move |i| {
            let at = animations.get(i)?.u32_at(0)?;
            Animation::new(animations.name(i)?, self.block.slice_from(at.into())?)
        }))
    }
}

/// What one animation shows, frame by frame.
#[derive(Debug, Clone, Copy)]
pub struct Animation<B> {
    src: B,
    name: Name,
    frames: u16,
    textures: B,
    palettes: B,
    materials: Dictionary<B>,
}

impl<B: Bytes> Animation<B> {
    fn new(name: Name, src: B) -> Result<Self> {
        src.expect_magic(0, b"M\0PT")
            .map_err(|_| Error::Invalid("animation signature"))?;
        // Each list is a run of names, as many as the count before it says.
        let names = |count: u64, at: u64| src.slice(src.u16_at(at)?.into(), count * 16);
        Ok(Animation {
            name,
            frames: src.u16_at(4)?,
            textures: names(src.u8_at(6)?.into(), 8)?,
            palettes: names(src.u8_at(7)?.into(), 10)?,
            materials: Dictionary::new(&src, 12)?,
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

    /// How many texture names it has.
    #[must_use]
    pub fn texture_count(&self) -> usize {
        self.textures.size() as usize / 16
    }

    /// How many palette names it has.
    #[must_use]
    pub fn palette_count(&self) -> usize {
        self.palettes.size() as usize / 16
    }

    /// The name of the texture that a keyframe's [`texture`](Keyframe::texture) stands for.
    ///
    /// # Errors
    /// `Invalid` if there is no such texture.
    pub fn texture_name(&self, index: u8) -> Result<Name> {
        let name = self.textures.array_at(u64::from(index) * 16);
        name.map(Name::new)
            .map_err(|_| Error::Invalid("no such texture name"))
    }

    /// The name of the palette that a keyframe's [`palette`](Keyframe::palette) stands for.
    ///
    /// # Errors
    /// `Invalid` if there is no such palette.
    pub fn palette_name(&self, index: u8) -> Result<Name> {
        let name = self.palettes.array_at(u64::from(index) * 16);
        name.map(Name::new)
            .map_err(|_| Error::Invalid("no such palette name"))
    }

    /// The materials whose texture it changes.
    pub fn materials(&self) -> impl ExactSizeIterator<Item = Result<Material<B>>> + '_ {
        (0..self.materials.len()).map(|i| {
            let (name, entry) = (self.materials.name(i)?, self.materials.get(i)?);
            let keyframes = self
                .src
                .slice(entry.u16_at(6)?.into(), u64::from(entry.u16_at(0)?) * 4)?;
            Ok(Material { name, keyframes })
        })
    }
}

/// When the texture and palette of one material change.
#[derive(Debug, Clone, Copy)]
pub struct Material<B> {
    /// The name of the material it is for.
    pub name: Name,
    keyframes: B,
}

/// From a frame on, a material shows a texture and a palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Keyframe {
    /// The frame it starts at.
    pub frame: u16,
    /// Which of the animation's texture names it is: see [`Animation::texture_name`].
    pub texture: u8,
    /// Which of the animation's palette names it is: see [`Animation::palette_name`].
    pub palette: u8,
}

impl<B: Bytes> Material<B> {
    /// How many keyframes it has.
    #[must_use]
    pub fn len(&self) -> usize {
        self.keyframes.size() as usize / 4
    }

    /// Whether it has none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// A keyframe.
    ///
    /// # Errors
    /// `Invalid` if there is no such keyframe.
    pub fn get(&self, index: usize) -> Result<Keyframe> {
        if index >= self.len() {
            return Err(Error::Invalid("no such keyframe"));
        }
        let at = index as u64 * 4;
        Ok(Keyframe {
            frame: self.keyframes.u16_at(at)?,
            texture: self.keyframes.u8_at(at + 2)?,
            palette: self.keyframes.u8_at(at + 3)?,
        })
    }

    /// The keyframes, in the order of the file, which is the order of their frames.
    pub fn keyframes(&self) -> impl ExactSizeIterator<Item = Result<Keyframe>> + '_ {
        (0..self.len()).map(|i| self.get(i))
    }

    /// What it shows at a frame: the last keyframe that is not after it, or the one with the lowest
    /// frame if there is none yet. `None` if there are no keyframes.
    pub fn at(&self, frame: u16) -> Result<Option<Keyframe>> {
        let (mut shown, mut first): (Option<Keyframe>, Option<Keyframe>) = (None, None);
        for key in self.keyframes() {
            let key = key?;
            if first.map_or(true, |first| key.frame < first.frame) {
                first = Some(key);
            }
            if key.frame <= frame && shown.map_or(true, |shown| key.frame >= shown.frame) {
                shown = Some(key);
            }
        }
        Ok(shown.or(first))
    }
}
