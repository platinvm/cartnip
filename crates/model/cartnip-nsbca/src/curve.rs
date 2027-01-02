use crate::Animation;
use cartnip_core::{Bytes, Error, Result};
use cartnip_nitro3d::{fx16, Steps};

/// A rotation over the frames of an animation.
#[derive(Debug, Clone, Copy)]
pub struct Rotation<B> {
    kind: RotationKind<B>,
    pivots: B,
    bases: B,
}

#[derive(Debug, Clone, Copy)]
enum RotationKind<B> {
    Constant(u16),
    Samples { data: B, steps: Steps },
}

impl<B: Bytes> Rotation<B> {
    pub(crate) fn new(
        animation: &Animation<B>,
        track: &B,
        at: u64,
        constant: bool,
    ) -> Result<Self> {
        let pivots = animation.src.slice_from(animation.pivots.into())?;
        let bases = animation.src.slice_from(animation.bases.into())?;
        let kind = if constant {
            RotationKind::Constant(track.u16_at(at)?)
        } else {
            let (info, offset) = (track.u32_at(at)?, track.u32_at(at + 4)?);
            let steps = Steps::from_code(animation.frames, info >> 30)?;
            let data = animation
                .src
                .slice(offset.into(), u64::from(steps.count()) * 2)?;
            RotationKind::Samples { data, steps }
        };
        Ok(Rotation {
            kind,
            pivots,
            bases,
        })
    }

    /// How the matrices are stored, unless it is a constant.
    #[must_use]
    pub fn steps(&self) -> Option<Steps> {
        match self.kind {
            RotationKind::Constant(_) => None,
            RotationKind::Samples { steps, .. } => Some(steps),
        }
    }

    /// The rotation at a frame, as a matrix for column vectors, `matrix[row][column]`. Between two
    /// stored matrices it is the value of each entry, blended. After the last frame it stays what
    /// it is there.
    ///
    /// # Errors
    /// `Invalid` or `OutOfBounds` if a matrix is not what the file says it is, and `Invalid` if the
    /// animation has no frames and the rotation is not a constant.
    pub fn at(&self, frame: u16) -> Result<[[f32; 3]; 3]> {
        let (data, steps) = match self.kind {
            RotationKind::Constant(index) => return self.matrix(index),
            RotationKind::Samples { ref data, steps } => (data, steps),
        };
        let (from, to, share) = steps.locate(frame).ok_or(Error::Invalid("no frames"))?;
        let a = self.matrix(data.u16_at(u64::from(from) * 2)?)?;
        let b = self.matrix(data.u16_at(u64::from(to) * 2)?)?;
        Ok(core::array::from_fn(|row| {
            core::array::from_fn(|column| {
                a[row][column] + (b[row][column] - a[row][column]) * share
            })
        }))
    }

    /// The matrix stored under `index`: in the list of pivots if its top bit is set, else in
    /// the list of the other kind.
    fn matrix(&self, index: u16) -> Result<[[f32; 3]; 3]> {
        let at = u64::from(index & 0x7FFF);
        // Both kinds are stored for row vectors, so they are transposed.
        let stored = if index & 0x8000 != 0 {
            pivot(&self.pivots.slice(at * 6, 6)?)?
        } else {
            basis(&self.bases.slice(at * 10, 10)?)?
        };
        Ok(core::array::from_fn(|row| {
            core::array::from_fn(|column| stored[column * 3 + row])
        }))
    }
}

/// A rotation around an axis: a flag word, and two numbers `a` and `b`. One entry is +1 or -1 and
/// the rest of its row and column is 0, and the four others are `a`, `b`, `-b` and `a`, up to their
/// signs. Returns the nine numbers in rows.
fn pivot(src: &impl Bytes) -> Result<[f32; 9]> {
    let flags = src.u16_at(0)?;
    let (a, b) = (fx16(src.u16_at(2)?), fx16(src.u16_at(4)?));
    let place = usize::from(flags & 15);
    if place > 8 {
        return Err(Error::Invalid("rotation pivot"));
    }
    let sign = |bit: u16, value: f32| if flags >> bit & 1 != 0 { -value } else { value };
    let mut rotation = [0.0; 9];
    rotation[place] = sign(4, 1.0);
    let free = (0..9).filter(|i| i / 3 != place / 3 && i % 3 != place % 3);
    for (i, value) in free.zip([a, b, sign(5, b), sign(6, a)]) {
        rotation[i] = value;
    }
    Ok(rotation)
}

/// Any rotation, as its first two rows: six numbers of 13 bits, in five words. The last is made of
/// the lowest three bits of each word. The third row is the cross product of the others.
fn basis(src: &impl Bytes) -> Result<[f32; 9]> {
    let word = |i: u64| src.u16_at(2 * i);
    let high = |i: u64| word(i).map(|w| f32::from(w as i16 >> 3) / 4096.0);
    let (x0, x1, x2, x3, x4) = (word(0)?, word(1)?, word(2)?, word(3)?, word(4)?);
    // Its sign is the lowest bit of the last word, and the rest is made of the low bits of the others.
    let low = [(x0, 9), (x1, 6), (x2, 3), (x3, 0)]
        .iter()
        .fold((x4 & 1) * 0xF000, |sum, (word, shift)| {
            sum | (word & 7) << shift
        });
    let first = [high(0)?, high(1)?, high(2)?];
    let second = [high(3)?, high(4)?, f32::from(low as i16) / 4096.0];
    let third = [
        first[1] * second[2] - first[2] * second[1],
        first[2] * second[0] - first[0] * second[2],
        first[0] * second[1] - first[1] * second[0],
    ];
    let mut rows = [0.0; 9];
    for (i, value) in first.into_iter().chain(second).chain(third).enumerate() {
        rows[i] = value;
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pivots_put_four_numbers_around_the_one() {
        // The one is in the middle and negative, a is 0.5, b is 0.25, and the others are -b and a.
        let mut data = [0; 6];
        data[..2].copy_from_slice(&(4u16 | 1 << 4 | 1 << 5).to_le_bytes());
        data[2..4].copy_from_slice(&0x0800u16.to_le_bytes());
        data[4..].copy_from_slice(&0x0400u16.to_le_bytes());
        assert_eq!(
            pivot(&&data[..]).unwrap(),
            [0.5, 0.0, 0.25, 0.0, -1.0, 0.0, -0.25, 0.0, 0.5]
        );
        data[0] = 9;
        assert!(pivot(&&data[..]).is_err());
    }

    fn words(words: [u16; 5]) -> [u8; 10] {
        let mut data = [0; 10];
        for (chunk, word) in data.chunks_mut(2).zip(words) {
            chunk.copy_from_slice(&word.to_le_bytes());
        }
        data
    }

    #[test]
    fn bases_keep_two_rows_and_cross_them() {
        // The first row is (0.5, 0, 0) and the second (0, 0.5, 0): the third is (0, 0, 0.25).
        let m = basis(&&words([0x4000, 0, 0, 0, 0x4000])[..]).unwrap();
        assert_eq!(m, [0.5, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.25]);
        // The low three bits of the words make the last number, and the lowest of the last word
        // is its sign: 0xF000 | 1 << 9 | 5 is -3579 in 1.3.12 units.
        let m = basis(&&words([0x0001, 0, 0, 5, 1])[..]).unwrap();
        assert_eq!(m[5], (0xF205u16 as i16) as f32 / 4096.0);
        let m = basis(&&words([0x0001, 0, 0, 5, 0])[..]).unwrap();
        assert_eq!(m[5], 517.0 / 4096.0);
        // A negative number has its sign in the top bit.
        let m = basis(&&words([0x8000, 0, 0, 0, 0])[..]).unwrap();
        assert_eq!(m[0], -1.0);
    }
}
