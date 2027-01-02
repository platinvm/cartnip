use crate::{Animation, CONSTANT};
use cartnip_core::{Bytes, Error, Result};
use cartnip_nitro3d::{fx16, Steps};

/// A rotation of the texture coordinates over the frames of an animation, as its sine and cosine.
#[derive(Debug, Clone, Copy)]
pub struct Rotation<B> {
    kind: Kind<B>,
}

#[derive(Debug, Clone, Copy)]
enum Kind<B> {
    Constant([f32; 2]),
    Samples { data: B, steps: Steps },
}

impl<B: Bytes> Rotation<B> {
    /// A rotation from its description: the word with the step, and what it leads to. A constant is
    /// the sine and the cosine in the halves of the second word; the others are pairs of 16 bits
    /// where that leads to.
    pub(crate) fn new(animation: &Animation<B>, info: u32, value: u32) -> Result<Self> {
        if info & CONSTANT != 0 {
            return Ok(Rotation {
                kind: Kind::Constant([fx16(value as u16), fx16((value >> 16) as u16)]),
            });
        }
        let steps = Steps::from_code(animation.frames, info >> 30)?;
        let data = animation
            .src
            .slice(value.into(), u64::from(steps.count()) * 4)?;
        Ok(Rotation {
            kind: Kind::Samples { data, steps },
        })
    }

    /// How the rotations are stored, unless it is a constant.
    #[must_use]
    pub fn steps(&self) -> Option<Steps> {
        match self.kind {
            Kind::Constant(_) => None,
            Kind::Samples { steps, .. } => Some(steps),
        }
    }

    /// The sine and cosine of the angle at a frame: between two stored rotations, each blended by
    /// itself. After the last frame it stays what it is there.
    ///
    /// # Errors
    /// `Invalid` if the animation has no frames and the rotation is not a constant.
    pub fn at(&self, frame: u16) -> Result<[f32; 2]> {
        let (data, steps) = match self.kind {
            Kind::Constant(value) => return Ok(value),
            Kind::Samples { ref data, steps } => (data, steps),
        };
        let (from, to, share) = steps.locate(frame).ok_or(Error::Invalid("no frames"))?;
        let read = |i: u32| -> Result<[f32; 2]> {
            let at = u64::from(i) * 4;
            Ok([fx16(data.u16_at(at)?), fx16(data.u16_at(at + 2)?)])
        };
        let (a, b) = (read(from)?, read(to)?);
        Ok(core::array::from_fn(|i| a[i] + (b[i] - a[i]) * share))
    }
}
