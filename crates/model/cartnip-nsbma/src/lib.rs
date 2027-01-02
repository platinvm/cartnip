//! NSBMA, the DS material colour animation.
//!
//! An [`Animation`] changes the colours of some materials of a model over its frames, to make them
//! pulse, glow or fade. Each [`Material`] in it has a [`Channel`] for each of its diffuse, ambient,
//! specular and emission colours and its alpha: a constant, or one value for every frame. The
//! materials are found by name in the model (`cartnip_nsbmd::Material`).
//!
//! # What was checked, and what was not
//!
//! This format has one reader to compare with, Nds4j (commit d6d1148), which says that it is the
//! only one, and it reads the frame count of a channel in 8 bits although the file has 13. Files
//! written by `tools/make_fixtures.py` were read by Nds4j, and the values of every channel match.
//! So do those of 112 of the 151 NSBMA files found in the NARCs of Pokemon Black, HeartGold and
//! Platinum (69, 58 and 24). The other 39 have an animation of more than 255 frames; there the
//! first values of each channel (as many as Nds4j's 8 bits count) match, and the rest has nothing
//! to be compared with: the layout was worked out from the files themselves (see the pull
//! request). Damaged and cut files give errors, never panics, and the crate does not allocate.
//!
//! Not checked against anything independent: which channel is which (Nds4j's order; the
//! pull request says what the files themselves show of it, which is only about diffuse, ambient,
//! emission and alpha, and nothing about specular), a step above 1 (the two top bits of a
//! channel's word, 0 in every file, refused as unsupported), and the unnamed 16 bits after the
//! frame count of an animation (0 in 122 files, 1 in 29), which are not used.
//!
//! ```no_run
//! use cartnip_nsbma::NsbmaExt;
//!
//! let file = std::fs::read("glow.nsbma").unwrap();
//! for animation in file.as_nsbma()?.animations()? {
//!     for material in animation?.materials() {
//!         let material = material?;
//!         println!("{:?}: {:?}", material.name, material.diffuse.color_at(0)?);
//!     }
//! }
//! # Ok::<(), cartnip_core::Error>(())
//! ```
#![no_std]

pub use cartnip_bgr555::Bgr555;
pub use cartnip_nitro3d::Name;

use cartnip_core::{Bytes, Error, Format, Result};
use cartnip_nitro3d::{Dictionary, Nitro3d};

/// A material colour animation file.
#[derive(Debug, Clone, Copy)]
pub struct Nsbma<B> {
    block: B,
}

impl<B: Bytes> Format<B> for Nsbma<B> {
    fn parse(src: B) -> Result<Self> {
        let file = Nitro3d::parse(src, b"BMA0")?;
        let block = file.find(b"MAT0")?.ok_or(Error::Invalid("no MAT0 block"))?;
        Dictionary::new(&block, 8)?;
        Ok(Nsbma { block })
    }
}

cartnip_core::probe_by_magic!(Nsbma, b"BMA0");

cartnip_core::ext_trait! {
    /// Adds [`as_nsbma`](NsbmaExt::as_nsbma) to any bytes.
    pub trait NsbmaExt {
        /// Interprets these bytes as a material colour animation file.
        fn as_nsbma -> Nsbma;
    }
}

impl<B: Bytes> Nsbma<B> {
    /// The animations. Most files have one.
    pub fn animations(&self) -> Result<impl ExactSizeIterator<Item = Result<Animation<B>>> + '_> {
        let animations = Dictionary::new(&self.block, 8)?;
        Ok((0..animations.len()).map(move |i| {
            let at = animations.get(i)?.u32_at(0)?;
            Animation::new(animations.name(i)?, self.block.slice_from(at.into())?)
        }))
    }
}

/// What one animation does to the materials, frame by frame.
#[derive(Debug, Clone, Copy)]
pub struct Animation<B> {
    src: B,
    name: Name,
    frames: u16,
    materials: Dictionary<B>,
}

impl<B: Bytes> Animation<B> {
    fn new(name: Name, src: B) -> Result<Self> {
        src.expect_magic(0, b"M\0AM")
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

    /// The materials it changes.
    pub fn materials(&self) -> impl ExactSizeIterator<Item = Result<Material<B>>> + '_ {
        (0..self.materials.len()).map(|i| {
            let (name, entry) = (self.materials.name(i)?, self.materials.get(i)?);
            let channel = |i: u64, wide| Channel::new(&self.src, entry.u32_at(i * 4)?, wide);
            Ok(Material {
                name,
                diffuse: channel(0, true)?,
                ambient: channel(1, true)?,
                specular: channel(2, true)?,
                emission: channel(3, true)?,
                alpha: channel(4, false)?,
            })
        })
    }
}

/// How the colours and the opacity of one material change.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Material<B> {
    /// The name of the material it is for.
    pub name: Name,
    /// How much light it reflects.
    pub diffuse: Channel<B>,
    /// How much ambient light it reflects.
    pub ambient: Channel<B>,
    /// How much light it reflects as a shine.
    pub specular: Channel<B>,
    /// Light it gives off by itself.
    pub emission: Channel<B>,
    /// Its opacity, from 0 to 31.
    pub alpha: Channel<B>,
}

/// A number that a material has at each frame: a colour, or the alpha.
#[derive(Debug, Clone, Copy)]
pub struct Channel<B> {
    kind: Kind<B>,
    /// Whether it is one of the colours, and not the alpha.
    colour: bool,
}

#[derive(Debug, Clone, Copy)]
enum Kind<B> {
    Constant(u16),
    /// One value for each frame, of 16 bits (the colours) or 8 (the alpha).
    Frames {
        data: B,
        wide: bool,
    },
}

/// What a channel's word holds: in bits 0 to 15 a value, or where the values are; in bits 16 to 28
/// how many frames; bit 29 says whether it is a constant; bits 30 and 31 are the step.
const CONSTANT: u32 = 1 << 29;

impl<B: Bytes> Channel<B> {
    fn new(animation: &B, word: u32, wide: bool) -> Result<Self> {
        if word & CONSTANT != 0 {
            return Ok(Channel {
                kind: Kind::Constant(word as u16),
                colour: wide,
            });
        }
        if word >> 30 != 0 {
            return Err(Error::Unsupported("step between stored values"));
        }
        let frames = u64::from(word >> 16 & 0x1FFF);
        let data = animation.slice((word & 0xFFFF).into(), frames * if wide { 2 } else { 1 })?;
        Ok(Channel {
            kind: Kind::Frames { data, wide },
            colour: wide,
        })
    }

    /// The value, if it is the same at every frame.
    #[must_use]
    pub fn constant(&self) -> Option<u16> {
        match self.kind {
            Kind::Constant(value) => Some(value),
            Kind::Frames { .. } => None,
        }
    }

    /// How many values are stored: one for a constant, else one for each frame.
    #[must_use]
    pub fn len(&self) -> usize {
        match self.kind {
            Kind::Constant(_) => 1,
            Kind::Frames { ref data, wide } => data.size() as usize >> u8::from(wide),
        }
    }

    /// Whether no value is stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The value at a frame. After the last frame it stays what it is there.
    ///
    /// # Errors
    /// `Invalid` if the channel has no frames.
    pub fn at(&self, frame: u16) -> Result<u16> {
        match self.kind {
            Kind::Constant(value) => Ok(value),
            Kind::Frames { ref data, wide } => {
                let last = self
                    .len()
                    .checked_sub(1)
                    .ok_or(Error::Invalid("no frames"))?;
                let index = usize::from(frame).min(last) as u64;
                if wide {
                    data.u16_at(index * 2)
                } else {
                    data.u8_at(index).map(u16::from)
                }
            }
        }
    }

    /// The colour at a frame: the value without its top bit, which colours do not use (no file
    /// tried has it set).
    ///
    /// # Errors
    /// `Invalid` for the alpha channel, which is not a colour; else as [`at`](Self::at).
    pub fn color_at(&self, frame: u16) -> Result<Bgr555> {
        if !self.colour {
            return Err(Error::Invalid("not a colour"));
        }
        self.at(frame).map(|value| Bgr555(value & 0x7FFF))
    }
}
