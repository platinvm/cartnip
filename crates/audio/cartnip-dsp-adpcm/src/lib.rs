//! DSP-ADPCM, the 4-bit sound codec of the GameCube, Wii, 3DS and later.
//!
//! This is the codec only. The 16 coefficients and the two samples of history come from the file
//! around the data, such as a BCSTM.
//!
//! ```
//! use cartnip_dsp_adpcm::Decoder;
//!
//! let mut decoder = Decoder::new([0; 16], [0, 0]);
//! let mut samples = Vec::new();
//! // One frame: a scale of 1 << 2, then the nibbles 1 and -1.
//! decoder.decode(&[0x02, 0x1F], 2, &mut samples)?;
//! assert_eq!(samples, [4, -4]);
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! Compared with vgmstream, and with ffmpeg on data where its missing rounding makes no
//! difference. Not checked: sound from real games, and the standalone `.dsp` file header, which
//! is not read here. There is no encoder.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{Error, Result};

/// Bytes in a frame: one byte of predictor and scale, then 7 bytes of samples.
pub const FRAME_LEN: usize = 8;

/// Samples in a frame.
pub const FRAME_SAMPLES: usize = 14;

/// How many bytes hold `samples` samples. The last frame may be cut after its last sample.
#[must_use]
pub const fn encoded_len(samples: u64) -> u64 {
    let rest = samples % FRAME_SAMPLES as u64;
    let last = if rest == 0 { 0 } else { 1 + rest.div_ceil(2) };
    samples / FRAME_SAMPLES as u64 * FRAME_LEN as u64 + last
}

/// The state of one channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decoder {
    coefs: [i16; 16],
    history: [i16; 2],
}

impl Decoder {
    /// `coefs` are 8 pairs. `history` is the sample before the first one to decode, then the
    /// sample before that.
    #[must_use]
    pub fn new(coefs: [i16; 16], history: [i16; 2]) -> Self {
        Decoder { coefs, history }
    }

    /// The last sample decoded, then the one before it.
    #[must_use]
    pub fn history(&self) -> [i16; 2] {
        self.history
    }

    /// Decodes `samples` samples from `data` and appends them to `out`.
    ///
    /// `data` starts at a frame. To go on with another call, `samples` must be a multiple of
    /// [`FRAME_SAMPLES`]. Nothing is changed if `data` is too short.
    pub fn decode(&mut self, data: &[u8], samples: usize, out: &mut Vec<i16>) -> Result<()> {
        if encoded_len(samples as u64) > data.len() as u64 {
            return Err(Error::Invalid("ADPCM data is too short"));
        }
        out.reserve(samples);
        let mut left = samples;
        for frame in data.chunks(FRAME_LEN) {
            if left == 0 {
                break;
            }
            let scale = 1i64 << (frame[0] & 0xF);
            // The hardware has 8 pairs, so the top bit is not used.
            let pair = usize::from(frame[0] >> 4 & 7) * 2;
            let (first, second) = (i64::from(self.coefs[pair]), i64::from(self.coefs[pair + 1]));
            let nibbles = frame[1..].iter().flat_map(|&b| [b >> 4, b & 0xF]);
            for nibble in nibbles.take(left) {
                let signed = i64::from(((nibble << 4) as i8) >> 4);
                let [last, before] = self.history;
                // Coefficients have 11 fraction bits; 1024 rounds to nearest.
                let sum = ((signed * scale) << 11)
                    + 1024
                    + first * i64::from(last)
                    + second * i64::from(before);
                let sample = (sum >> 11).clamp(i16::MIN.into(), i16::MAX.into()) as i16;
                self.history = [sample, last];
                out.push(sample);
                left -= 1;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn lengths() {
        assert_eq!(
            [0, 1, 2, 3, 13, 14, 15].map(encoded_len),
            [0, 2, 2, 3, 8, 8, 10]
        );
        // The largest count must not overflow.
        assert!(encoded_len(u64::MAX) > u64::MAX / 2);
    }

    #[test]
    fn extreme_values_clamp() {
        let mut decoder = Decoder::new([i16::MIN; 16], [i16::MIN; 2]);
        let mut out = Vec::new();
        decoder.decode(&[0x0F, 0x78], 2, &mut out).unwrap();
        assert_eq!(out, [i16::MAX, i16::MIN]);
    }

    #[test]
    fn short_data_changes_nothing() {
        let mut decoder = Decoder::new([0; 16], [1, 2]);
        let mut out = vec![7];
        assert!(decoder.decode(&[0; 8], 15, &mut out).is_err());
        assert!(decoder.decode(&[0; 8], usize::MAX, &mut out).is_err());
        assert_eq!((out, decoder.history()), (vec![7], [1, 2]));
    }
}
