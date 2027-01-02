//! ETC1 (Ericsson Texture Compression): 4x4 pixels in 64 bits.
//!
//! Decodes single blocks. How blocks are arranged is up to the texture format around them.
//!
//! # What was checked, and what was not
//!
//! 1024 random blocks, 86 of them with differential sums outside the 5-bit range, decode to the
//! same pixels as texture2ddecoder 1.0.6 (`tools/make_fixtures.py`). Every flipped bit of 64 of
//! them decodes without a panic; a block has no invalid form, so there are no errors to return.
//! Not checked: blocks from real textures, and any encoder's output.
#![no_std]

const MODIFIERS: [[i32; 2]; 8] = [
    [2, 8],
    [5, 17],
    [9, 29],
    [13, 42],
    [18, 60],
    [24, 80],
    [33, 106],
    [47, 183],
];

/// Decodes a block to RGB, row by row.
///
/// The first byte of a block in the ETC1 specification is the highest byte of `bits`. So use
/// `u64::from_be_bytes` for standard files, and `u64::from_le_bytes` for 3DS textures.
#[must_use]
pub fn decode_block(bits: u64) -> [[u8; 3]; 16] {
    let field = |at: u32, len: u32| (bits >> at & ((1 << len) - 1)) as i32;
    let flip = field(32, 1) != 0;
    let differential = field(33, 1) != 0;
    let mut bases = [[0i32; 3]; 2];
    for (channel, top) in [60, 52, 44].into_iter().enumerate() {
        if differential {
            let first = field(top - 1, 5);
            // A 3-bit signed difference. Valid files never leave the 5-bit range.
            let delta = (field(top - 4, 3) ^ 4) - 4;
            let second = (first + delta) & 31;
            bases[0][channel] = first << 3 | first >> 2;
            bases[1][channel] = second << 3 | second >> 2;
        } else {
            bases[0][channel] = field(top, 4) * 17;
            bases[1][channel] = field(top - 4, 4) * 17;
        }
    }
    let tables = [
        MODIFIERS[field(37, 3) as usize],
        MODIFIERS[field(34, 3) as usize],
    ];
    let mut out = [[0; 3]; 16];
    for x in 0..4 {
        for y in 0..4 {
            // Within a block, pixels go down columns.
            let i = (x * 4 + y) as u32;
            let half = usize::from(if flip { y >= 2 } else { x >= 2 });
            let size = tables[half][field(i, 1) as usize];
            let delta = if field(i + 16, 1) != 0 { -size } else { size };
            out[y * 4 + x] = bases[half].map(|base| (base + delta).clamp(0, 255) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn individual_mode_uses_both_halves() {
        // Left half red 15, right half blue 15, smallest modifiers, every index 0 (+2).
        let block = decode_block(0xF000_0F00 << 32);
        assert_eq!(block[0], [255, 2, 2]);
        assert_eq!(block[3], [2, 2, 255]);
    }

    #[test]
    fn differential_mode_adds_a_signed_step() {
        // Red 16 with a step of -1, the other channels 0.
        let block = decode_block(0x8700_0002 << 32);
        assert_eq!((block[0][0], block[3][0]), (134, 125));
    }
}
