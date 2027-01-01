//! Backwards LZ ("BLZ"), used for DS ARM9 binaries and overlays and the 3DS `.code` section.
//!
//! The data is decompressed from the end towards the start, over itself. Its header is a footer:
//! the last 8 bytes. An optional uncompressed part comes first.
//!
//! # What was checked, and what was not
//!
//! Decoding was compared with files written by ndspy 4.2.0 (`ndspy.codeCompression`: text-like data,
//! matches at the largest distance, long runs, a part left uncompressed, data stored as it is), which
//! reads them back to the same bytes, as does pyctr 0.7.6 (`decompress_code`, the 3DS `.code` reader).
//! Outside the repository it also agreed with both on thousands of random files from ndspy's writer.
//! Every cut and every damaged byte of the test files gives an error or a result that is at most 9
//! times the input (the most a valid block can expand to), never a panic; memory is reserved only
//! up to that.
//!
//! Not checked: encoders other than ndspy's, and any real game file. This crate is more lenient than
//! ndspy and pyctr about damaged data: it does not require the footer padding to be `0xFF`, and it
//! stops when the output is complete, without insisting that all of the input was used. ndspy
//! guesses at data appended after the block; this crate does not, so `data` must end where the block
//! does.

#![no_std]

extern crate alloc;

use alloc::{vec, vec::Vec};
use cartnip_core::{le, Error, Result};

/// Largest output this crate will produce: 256 MiB.
pub const LIMIT: usize = 256 << 20;

const TRUNCATED: Error = Error::Invalid("compressed data ends too early");

/// Decompresses `data`, which must end exactly where the compressed block does.
///
/// A footer that says "not compressed" yields a plain copy.
pub fn decompress(data: &[u8]) -> Result<Vec<u8>> {
    let footer = data.last_chunk::<8>().ok_or(TRUNCATED)?;
    let extra = le::u32(footer, 4) as usize;
    if extra == 0 {
        return Ok(data.to_vec());
    }
    let info = le::u32(footer, 0) as usize;
    let (packed, footer_len) = (info & 0xFF_FFFF, info >> 24);
    if packed > data.len() || footer_len < 8 || footer_len > packed {
        return Err(Error::Invalid("backwards LZ footer"));
    }
    let size = data.len().checked_add(extra).filter(|&n| n <= LIMIT);
    let size = size.ok_or(Error::Unsupported("decompressed size is over the limit"))?;
    let stop = data.len() - packed;
    // A match turns 2 bytes into at most 18, plus a flag byte for every 8 of them.
    if size - stop > packed.saturating_mul(9) {
        return Err(Error::Invalid("backwards LZ output size"));
    }

    let mut out = vec![0; size];
    out[..stop].copy_from_slice(&data[..stop]);
    let mut src = data.len() - footer_len;
    let mut dst = size;
    let mut next = || -> Result<u8> {
        if src <= stop {
            return Err(TRUNCATED);
        }
        src -= 1;
        Ok(data[src])
    };
    while dst > stop {
        let flags = next()?;
        for bit in (0..8).rev() {
            if dst == stop {
                break;
            }
            if flags >> bit & 1 == 0 {
                dst -= 1;
                out[dst] = next()?;
                continue;
            }
            let (high, low) = (next()?, next()?);
            let back = (usize::from(high & 0xF) << 8 | usize::from(low)) + 3;
            if back > size - dst {
                return Err(Error::Invalid("LZ match starts outside the output"));
            }
            for _ in 0..(usize::from(high >> 4) + 3).min(dst - stop) {
                dst -= 1;
                out[dst] = out[dst + back];
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_literals_and_matches() {
        // Read backwards: flags, 'c', 'b', 'a', then two 18-byte matches from 3 ahead.
        let mut data = b"HEAD".to_vec();
        data.extend([0x00, 0xF0, 0x00, 0xF0, b'a', b'b', b'c', 0b0001_1000]);
        let packed = 8 + 8;
        let size = 4 + 3 + 18 * 2;
        let total = 4 + packed;
        data.extend((packed as u32 | 8 << 24).to_le_bytes());
        data.extend((size as u32 - total as u32).to_le_bytes());
        let out = decompress(&data).unwrap();
        assert_eq!(out.len(), size);
        assert_eq!(&out[..4], b"HEAD");
        assert_eq!(out[4..], b"abc".repeat(13));
        // Cutting into the packed part makes the footer point before the start.
        assert!(decompress(&data[5..]).is_err());
    }

    #[test]
    fn zero_growth_means_uncompressed() {
        assert_eq!(
            decompress(&[1, 2, 3, 4, 0, 0, 0, 0]).unwrap(),
            [1, 2, 3, 4, 0, 0, 0, 0]
        );
    }
}
