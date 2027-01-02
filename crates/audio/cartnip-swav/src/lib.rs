//! SWAV, a DS sound sample: PCM or IMA ADPCM.
//!
//! ADPCM is compared with Python's `audioop`, and the fields with what ndspy reads back. Not
//! checked: real game samples, a looped ADPCM sample, and the clamp at -0x7FFF (`audioop` stops at
//! -0x8000, so the fixtures end before it; the limit is taken from GBATEK).
//!
//! The stored size is a whole number of 32-bit words, so PCM8 and PCM16 data never end in half a
//! sample, and a stray last byte cannot occur. ADPCM data starts with a 4-byte decoder state, so
//! ADPCM of no words at all is an [`Error::Invalid`]. An unknown encoding code is also invalid:
//! the code is a fixed field with three values, not a variant that might be added.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{le, Bytes, Error, Format, Result};

/// How a sample is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Encoding {
    /// Signed 8-bit.
    Pcm8,
    /// Signed 16-bit.
    Pcm16,
    /// IMA ADPCM, 4 bits per sample.
    Adpcm,
}

/// One mono sample, as stored in a SWAR. A standalone `.swav` file has 24 more bytes in front.
#[derive(Debug, Clone, Copy)]
pub struct Swav<B> {
    data: B,
    encoding: Encoding,
    rate: u16,
    loop_start: Option<u16>,
}

impl<B: Bytes> Format<B> for Swav<B> {
    fn parse(src: B) -> Result<Self> {
        let head: [u8; 12] = src.array_at(0)?;
        let encoding = match head[0] {
            0 => Encoding::Pcm8,
            1 => Encoding::Pcm16,
            2 => Encoding::Adpcm,
            _ => return Err(Error::Invalid("SWAV sample encoding")),
        };
        let start = le::u16(&head, 6);
        // Both lengths count 32-bit words.
        let size = (u64::from(start) + u64::from(le::u32(&head, 8))) * 4;
        if encoding == Encoding::Adpcm && size < 4 {
            return Err(Error::Invalid("SWAV ADPCM has no decoder state"));
        }
        Ok(Swav {
            data: src.slice(12, size)?,
            encoding,
            rate: le::u16(&head, 2),
            loop_start: (head[1] != 0).then_some(start),
        })
    }
}

impl<B: Bytes> Swav<B> {
    /// How the sample is stored.
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// Samples per second.
    pub fn sample_rate(&self) -> u16 {
        self.rate
    }

    /// The decoded sample a loop jumps back to, if it loops.
    pub fn loop_start(&self) -> Option<usize> {
        self.loop_start.map(|words| {
            let words = usize::from(words);
            match self.encoding {
                Encoding::Pcm8 => words * 4,
                Encoding::Pcm16 => words * 2,
                // The first word is the decoder's starting state.
                Encoding::Adpcm => words.saturating_sub(1) * 8,
            }
        })
    }

    /// The sample as stored.
    pub fn data(&self) -> &B {
        &self.data
    }

    /// Decodes to signed 16-bit samples.
    pub fn decode(&self) -> Result<Vec<i16>> {
        let data = self.data.read_all()?;
        Ok(match self.encoding {
            Encoding::Pcm8 => data.iter().map(|&b| i16::from(b as i8) << 8).collect(),
            Encoding::Pcm16 => data
                .chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]))
                .collect(),
            Encoding::Adpcm => decode_adpcm(&data),
        })
    }
}

#[rustfmt::skip]
const STEPS: [u16; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408,
    449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066,
    2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630,
    9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

/// Decodes IMA ADPCM that starts with the four-byte header of a SWAV: the first sample, the step
/// index and a zero. The header itself gives no sample, and the nibbles follow, low one first.
/// Streams (`cartnip-strm`) hold a block of this for every stretch of samples. Data shorter than
/// the header gives no samples.
pub fn decode_adpcm(data: &[u8]) -> Vec<i16> {
    let Some((head, body)) = data.split_first_chunk::<4>() else {
        return Vec::new();
    };
    let mut value = i32::from(i16::from_le_bytes([head[0], head[1]]));
    let mut index = usize::from(head[2] & 0x7F).min(88);
    let mut out = Vec::with_capacity(body.len() * 2);
    for nibble in body.iter().flat_map(|b| [b & 0xF, b >> 4]) {
        let step = i32::from(STEPS[index]);
        let mut diff = step >> 3;
        for (bit, shift) in [(1, 2), (2, 1), (4, 0)] {
            if nibble & bit != 0 {
                diff += step >> shift;
            }
        }
        // The DS clamps to +-0x7FFF and never reaches -0x8000.
        let next = if nibble & 8 != 0 {
            value - diff
        } else {
            value + diff
        };
        value = next.clamp(-0x7FFF, 0x7FFF);
        index = match nibble & 7 {
            n @ 4..=7 => (index + usize::from(n - 3) * 2).min(88),
            _ => index.saturating_sub(1),
        };
        out.push(value as i16);
    }
    out
}

/// Adds [`as_swav`](SwavExt::as_swav) to any bytes.
pub trait SwavExt: Bytes {
    /// Interprets these bytes as a headerless sample.
    #[allow(clippy::wrong_self_convention)]
    fn as_swav(self) -> Result<Swav<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> SwavExt for B {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adpcm_follows_the_step_table() {
        // Step 7: nibble 7 adds 0+7+3+1, then the index has moved up 8 to step 16.
        assert_eq!(decode_adpcm(&[0, 0, 0, 0, 0x87]), [11, 9]);
    }

    #[test]
    fn pcm_and_loops() {
        let data = [
            0, 1, 0x40, 0x1F, 0, 0, 1, 0, 1, 0, 0, 0, 0x80, 0, 1, 2, 3, 4, 5, 6,
        ];
        let wave = (&data[..]).parse_as::<Swav<_>>().unwrap();
        assert_eq!((wave.sample_rate(), wave.loop_start()), (8000, Some(4)));
        assert_eq!(wave.decode().unwrap()[..2], [-0x8000, 0]);
    }
}
