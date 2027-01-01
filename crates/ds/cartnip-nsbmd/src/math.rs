use cartnip_core::{Bytes, Error, Result};
use cartnip_nitro3d::{fx16, fx32};

/// A 4x4 matrix for column vectors, as `matrix[row][column]`.
pub type Matrix = [[f32; 4]; 4];

pub(crate) const IDENTITY: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

pub(crate) fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    core::array::from_fn(|row| {
        core::array::from_fn(|column| (0..4).map(|k| a[row][k] * b[k][column]).sum())
    })
}

/// Transforms a point if `w` is 1, or a direction if it is 0.
pub(crate) fn transform(matrix: &Matrix, v: [f32; 3], w: f32) -> [f32; 3] {
    core::array::from_fn(|row| {
        (0..3).map(|k| matrix[row][k] * v[k]).sum::<f32>() + matrix[row][3] * w
    })
}

pub(crate) fn scaling(scale: [f32; 3]) -> Matrix {
    let mut matrix = IDENTITY;
    for (i, scale) in scale.into_iter().enumerate() {
        matrix[i][i] = scale;
    }
    matrix
}

/// Reads fixed-point numbers one after the other.
pub(crate) struct Numbers<'a, B> {
    src: &'a B,
    pos: u64,
}

impl<'a, B: Bytes> Numbers<'a, B> {
    pub(crate) fn new(src: &'a B, pos: u64) -> Self {
        Numbers { src, pos }
    }

    pub(crate) fn short(&mut self) -> Result<f32> {
        self.pos += 2;
        self.src.u16_at(self.pos - 2).map(fx16)
    }

    pub(crate) fn long<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut out = [0.0; N];
        for value in &mut out {
            *value = fx32(self.src.u32_at(self.pos)?);
            self.pos += 4;
        }
        Ok(out)
    }

    pub(crate) fn skip(&mut self, bytes: u64) {
        self.pos += bytes;
    }
}

/// A node's transform. A word of flags says which parts are left out because they do nothing.
pub(crate) fn node_transform<B: Bytes>(src: &B) -> Result<Matrix> {
    let flags = src.u16_at(0)?;
    let absent = |bit: u16| flags >> bit & 1 != 0;
    let sign = |bit: u16| if absent(bit) { -1.0 } else { 1.0 };
    let mut numbers = Numbers::new(src, 2);
    let first = numbers.short()?;
    let translation = if absent(0) { [0.0; 3] } else { numbers.long()? };
    // Stored for row vectors, so transposed below.
    let mut rotation = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    if !absent(1) {
        if flags & 8 != 0 {
            // One entry is +-1 and the rest of its row and column is 0. Only two of the
            // remaining four are stored, as the others equal them up to their sign.
            let pivot = usize::from(flags >> 4 & 15);
            if pivot > 8 {
                return Err(Error::Invalid("rotation pivot"));
            }
            let (a, b) = (numbers.short()?, numbers.short()?);
            let rest = [a, b, sign(9) * b, sign(10) * a];
            rotation = [0.0; 9];
            rotation[pivot] = sign(8);
            let free = (0..9).filter(|i| i / 3 != pivot / 3 && i % 3 != pivot % 3);
            for (i, value) in free.zip(rest) {
                rotation[i] = value;
            }
        } else {
            rotation[0] = first;
            for value in &mut rotation[1..] {
                *value = numbers.short()?;
            }
        }
    }
    let scale = if absent(2) { [1.0; 3] } else { numbers.long()? };
    let mut matrix = IDENTITY;
    for row in 0..3 {
        for column in 0..3 {
            matrix[row][column] = rotation[column * 3 + row] * scale[column];
        }
        matrix[row][3] = translation[row];
    }
    Ok(matrix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pivots_fill_the_right_places() {
        // Pivot at the centre and negative; A = 0.5, B = 0.25; -B, +A.
        let flags: u16 = 1 | 4 | 8 | 4 << 4 | 1 << 8 | 1 << 9;
        let mut data = [0; 8];
        data[..2].copy_from_slice(&flags.to_le_bytes());
        data[4..6].copy_from_slice(&0x0800u16.to_le_bytes());
        data[6..8].copy_from_slice(&0x0400u16.to_le_bytes());
        let m = node_transform(&&data[..]).unwrap();
        assert_eq!(m[0][..3], [0.5, 0.0, -0.25]);
        assert_eq!(m[1][..3], [0.0, -1.0, 0.0]);
        assert_eq!(m[2][..3], [0.25, 0.0, 0.5]);
    }
}
