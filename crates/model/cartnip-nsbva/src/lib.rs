//! NSBVA, the DS visibility animation.
//!
//! An [`Animation`] shows and hides the nodes of a model over its frames, to make parts appear,
//! blink or vanish (a closing eyelid, a flame that flickers). For every frame it holds one bit per
//! node of the model (`cartnip_nsbmd`): set if that node and what hangs from it is drawn.
//!
//! # What was checked, and what was not
//!
//! This format has one reader to compare with, Nds4j (commit d6d1148), whose documentation says it
//! took the layout from another program and can write the files back exactly (we did not check
//! that). Files written by `tools/make_fixtures.py` were read by Nds4j, and every bit matches; so do
//! the 38 NSBVA files found in the NARCs of Pokemon Black, HeartGold and Platinum (see the pull
//! request for the counts). Nothing else reads this format, so it was not compared with a second
//! reader or with a game. Damaged and cut files give errors, never panics, and the crate does not
//! allocate.
//!
//! Checked without Nds4j, on the real files only: the bits run frame after frame with the nodes of
//! a frame in order, least significant bit first (in the 35 animations whose node count is not a
//! multiple of 8, that reading changes far fewer bits between neighbouring frames than the others
//! tried; the pull request has the numbers). Not checked: that the node numbers are those of the
//! model, and the unnamed 16 bits at the end of the header of an animation (0 in every file tried),
//! which are not used. The size in the header is not used either (it is what the bits need in every
//! file tried).
//!
//! ```no_run
//! use cartnip_nsbva::NsbvaExt;
//!
//! let file = std::fs::read("eyes.nsbva").unwrap();
//! for animation in file.as_nsbva()?.animations()? {
//!     let animation = animation?;
//!     println!("{} nodes, node 0 shown at frame 0: {}", animation.nodes(), animation.is_visible(0, 0)?);
//! }
//! # Ok::<(), cartnip_core::Error>(())
//! ```
#![no_std]

pub use cartnip_nitro3d::Name;

use cartnip_core::{Bytes, Error, Format, Result};
use cartnip_nitro3d::{Dictionary, Nitro3d};

/// A visibility animation file.
#[derive(Debug, Clone, Copy)]
pub struct Nsbva<B> {
    block: B,
}

impl<B: Bytes> Format<B> for Nsbva<B> {
    fn parse(src: B) -> Result<Self> {
        let file = Nitro3d::parse(src, b"BVA0")?;
        let block = file.find(b"VIS0")?.ok_or(Error::Invalid("no VIS0 block"))?;
        Dictionary::new(&block, 8)?;
        Ok(Nsbva { block })
    }
}

cartnip_core::probe_by_magic!(Nsbva, b"BVA0");

cartnip_core::ext_trait! {
    /// Adds [`as_nsbva`](NsbvaExt::as_nsbva) to any bytes.
    pub trait NsbvaExt {
        /// Interprets these bytes as a visibility animation file.
        fn as_nsbva -> Nsbva;
    }
}

impl<B: Bytes> Nsbva<B> {
    /// The animations. Most files have one.
    pub fn animations(&self) -> Result<impl ExactSizeIterator<Item = Result<Animation<B>>> + '_> {
        let animations = Dictionary::new(&self.block, 8)?;
        Ok((0..animations.len()).map(move |i| {
            let at = animations.get(i)?.u32_at(0)?;
            Animation::new(animations.name(i)?, self.block.slice_from(at.into())?)
        }))
    }
}

/// Which nodes are shown at each frame.
#[derive(Debug, Clone, Copy)]
pub struct Animation<B> {
    name: Name,
    frames: u16,
    nodes: u16,
    /// One bit for each node of each frame, frame after frame, least significant bit first, in whole
    /// 32-bit words.
    bits: B,
}

impl<B: Bytes> Animation<B> {
    fn new(name: Name, src: B) -> Result<Self> {
        src.expect_magic(0, b"V\0AV")
            .map_err(|_| Error::Invalid("animation signature"))?;
        let (frames, nodes) = (src.u16_at(4)?, src.u16_at(6)?);
        let words = (u64::from(frames) * u64::from(nodes)).div_ceil(32);
        Ok(Animation {
            name,
            frames,
            nodes,
            bits: src.slice(12, words * 4)?,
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

    /// How many nodes it says something about: the first ones of the model.
    #[must_use]
    pub fn nodes(&self) -> u16 {
        self.nodes
    }

    /// Whether a node is shown at a frame. After the last frame it stays what it is there.
    ///
    /// # Errors
    /// `Invalid` if the node is not one of [`nodes`](Self::nodes), or there are no frames.
    pub fn is_visible(&self, node: u16, frame: u16) -> Result<bool> {
        if node >= self.nodes {
            return Err(Error::Invalid("node out of range"));
        }
        let last = self
            .frames
            .checked_sub(1)
            .ok_or(Error::Invalid("no frames"))?;
        let bit = u64::from(frame.min(last)) * u64::from(self.nodes) + u64::from(node);
        Ok(self.bits.u8_at(bit / 8)? >> (bit % 8) & 1 != 0)
    }
}
