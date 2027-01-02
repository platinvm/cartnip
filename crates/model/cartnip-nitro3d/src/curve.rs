use crate::{fx16, fx32, Steps};
use cartnip_core::{Bytes, Error, Result};

/// A number that an animation changes over its frames, such as a translation along one axis.
///
/// It is a constant, or the values stored for [`Steps`], with a straight line between two.
#[derive(Debug, Clone, Copy)]
pub struct Curve<B> {
    kind: Kind<B>,
}

#[derive(Debug, Clone, Copy)]
enum Kind<B> {
    Constant(f32),
    Samples {
        data: B,
        steps: Steps,
        narrow: bool,
        size: u64,
    },
}

impl<B: Bytes> Curve<B> {
    /// A curve that has the same value at every frame.
    #[must_use]
    pub fn constant(value: f32) -> Self {
        Curve {
            kind: Kind::Constant(value),
        }
    }

    /// The curve whose values are stored at `offset` in `src`, as 4.12 numbers of 16 bits if
    /// `narrow`, else 20.12 numbers of 32 bits. With `pair` each is followed by a second number of
    /// the same kind (the inverse of a scale), which is not used.
    ///
    /// # Errors
    /// `OutOfBounds` if they do not all fit in `src`.
    pub fn samples(src: &B, offset: u64, steps: Steps, narrow: bool, pair: bool) -> Result<Self> {
        let size = if narrow { 2 } else { 4 } * if pair { 2 } else { 1 };
        // All of it must be there now, so that sampling it cannot fail halfway.
        let data = src.slice(offset, u64::from(steps.count()) * size)?;
        Ok(Curve {
            kind: Kind::Samples {
                data,
                steps,
                narrow,
                size,
            },
        })
    }

    /// The value, if it is the same at every frame.
    #[must_use]
    pub fn constant_value(&self) -> Option<f32> {
        match self.kind {
            Kind::Constant(value) => Some(value),
            Kind::Samples { .. } => None,
        }
    }

    /// How the values are stored, unless it is a constant.
    #[must_use]
    pub fn steps(&self) -> Option<Steps> {
        match self.kind {
            Kind::Constant(_) => None,
            Kind::Samples { steps, .. } => Some(steps),
        }
    }

    /// The value at a frame. After the last frame it stays what it is there.
    ///
    /// # Errors
    /// `Invalid` if the animation has no frames and the curve is not a constant.
    pub fn at(&self, frame: u16) -> Result<f32> {
        let Kind::Samples {
            ref data,
            steps,
            narrow,
            size,
        } = self.kind
        else {
            return self.constant_value().ok_or(Error::Invalid("curve"));
        };
        let (from, to, share) = steps.locate(frame).ok_or(Error::Invalid("no frames"))?;
        let read = |i: u32| {
            let at = u64::from(i) * size;
            if narrow {
                data.u16_at(at).map(fx16)
            } else {
                data.u32_at(at).map(fx32)
            }
        };
        let (a, b) = (read(from)?, read(to)?);
        Ok(a + (b - a) * share)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_read_what_is_stored() {
        // Frames 0, 2, 4 and then 5, as 20.12 numbers: 1, 3, -1, 0.5, after a byte of padding.
        let mut data = [0u8; 17];
        for (i, value) in [4096i32, 3 * 4096, -4096, 2048].into_iter().enumerate() {
            data[1 + 4 * i..5 + 4 * i].copy_from_slice(&value.to_le_bytes());
        }
        let steps = Steps::new(6, 2).unwrap();
        let curve = Curve::samples(&&data[..], 1, steps, false, false).unwrap();
        let at = |frame| curve.at(frame).unwrap();
        assert_eq!(
            (at(0), at(1), at(2), at(3), at(4), at(5)),
            (1.0, 2.0, 3.0, 1.0, -1.0, 0.5)
        );
        assert_eq!((at(6), at(u16::MAX)), (0.5, 0.5));
        assert_eq!((curve.constant_value(), curve.steps()), (None, Some(steps)));
        // 16 bits, each followed by another that is skipped.
        let narrow = Curve::samples(&&data[..], 1, steps, true, true).unwrap();
        assert_eq!((narrow.at(0).unwrap(), narrow.at(2).unwrap()), (1.0, 3.0));
        // It must all be there.
        assert!(Curve::samples(&&data[..], 2, steps, false, false).is_err());
        assert!(Curve::samples(&&data[..], u64::MAX, steps, true, false).is_err());
        let constant = Curve::<&[u8]>::constant(-2.5);
        assert_eq!(
            (constant.at(9).unwrap(), constant.constant_value()),
            (-2.5, Some(-2.5))
        );
        // No frames, nothing to read.
        let empty = Curve::samples(&&data[..], 0, Steps::new(0, 1).unwrap(), false, false).unwrap();
        assert!(empty.at(0).is_err());
    }
}
