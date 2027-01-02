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
//!
//! # A footer that grows nothing
//!
//! If the growth in the footer (the last 4 bytes) is 0, the data is not compressed: nothing
//! could be decompressed to the same size. That is not an error. The result is the whole input,
//! footer included, unchanged, which is what ndspy 4.2.0 does with data that is "probably not
//! compressed". The [`Info`] of such data has the same compressed and decompressed size, and
//! nothing else tells it apart. A footer that is not valid, with a growth that is not 0, is an
//! error.
//!
//! # The same functions as the other compression crates
//!
//! [`decompress`], [`decompress_into`] with a limit, and [`measure`], which decodes through a
//! window of 8 KiB instead of an output buffer, so it does not allocate. [`Info`] has no scheme:
//! there is no header to read it from.

#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{le, Error, Result};
use cartnip_cx_common::TRUNCATED;

/// Largest output [`decompress`] will produce: 256 MiB.
pub const LIMIT: usize = cartnip_cx_common::DEFAULT_LIMIT;

const OVER_LIMIT: Error = Error::Unsupported("decompressed size is over the limit");

/// What a compressed block says about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    /// Size of the block: all of the input, as it must end where the block does.
    pub compressed_size: usize,
    /// Size of the output.
    pub decompressed_size: usize,
}

/// Where the decoder reads and writes bytes that have been put out.
trait Output {
    fn put(&mut self, at: usize, byte: u8);
    fn get(&self, at: usize) -> u8;
}

impl Output for Vec<u8> {
    fn put(&mut self, at: usize, byte: u8) {
        self[at] = byte;
    }
    fn get(&self, at: usize) -> u8 {
        self[at]
    }
}

/// The last 8 KiB written. A match reaches back at most 4098 bytes, in output order.
struct Window([u8; 8192]);

impl Output for Window {
    fn put(&mut self, at: usize, byte: u8) {
        self.0[at & 8191] = byte;
    }
    fn get(&self, at: usize) -> u8 {
        self.0[at & 8191]
    }
}

/// What the footer says, checked against the input.
struct Plan {
    /// Size of the output.
    size: usize,
    /// Where the compressed part starts.
    stop: usize,
    /// Bytes the footer takes up.
    footer_len: usize,
}

/// Reads the footer. `None` means "not compressed".
fn plan(data: &[u8], limit: usize) -> Result<Option<Plan>> {
    let footer = data.last_chunk::<8>().ok_or(TRUNCATED)?;
    let extra = le::u32(footer, 4) as usize;
    if extra == 0 {
        return Ok(None);
    }
    let info = le::u32(footer, 0) as usize;
    let (packed, footer_len) = (info & 0xFF_FFFF, info >> 24);
    if packed > data.len() || footer_len < 8 || footer_len > packed {
        return Err(Error::Invalid("backwards LZ footer"));
    }
    let size = data.len().checked_add(extra).filter(|&n| n <= limit);
    let size = size.ok_or(OVER_LIMIT)?;
    let stop = data.len() - packed;
    // A match turns 2 bytes into at most 18, plus a flag byte for every 8 of them.
    if size - stop > packed.saturating_mul(9) {
        return Err(Error::Invalid("backwards LZ output size"));
    }
    Ok(Some(Plan {
        size,
        stop,
        footer_len,
    }))
}

/// Decodes the compressed part of `data`, from the end, into `out`. The part before `stop` is
/// not touched.
fn decode(data: &[u8], plan: &Plan, out: &mut impl Output) -> Result<()> {
    let Plan {
        size,
        stop,
        footer_len,
    } = *plan;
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
                out.put(dst, next()?);
                continue;
            }
            let (high, low) = (next()?, next()?);
            let back = (usize::from(high & 0xF) << 8 | usize::from(low)) + 3;
            if back > size - dst {
                return Err(Error::Invalid("LZ match starts outside the output"));
            }
            for _ in 0..(usize::from(high >> 4) + 3).min(dst - stop) {
                dst -= 1;
                out.put(dst, out.get(dst + back));
            }
        }
    }
    Ok(())
}

/// Decompresses `data`, which must end exactly where the compressed block does, into a new
/// vector. Fails if the output would be larger than [`LIMIT`].
///
/// Data that is not compressed (see the crate documentation) is returned as it is.
pub fn decompress(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    decompress_into(data, &mut out, LIMIT)?;
    Ok(out)
}

/// Decompresses `data` into `out`, replacing its contents but reusing its memory.
///
/// Fails if the output would be larger than `limit`. `out` is empty after an error.
pub fn decompress_into(data: &[u8], out: &mut Vec<u8>, limit: usize) -> Result<Info> {
    out.clear();
    let Some(plan) = plan(data, limit)? else {
        if data.len() > limit {
            return Err(OVER_LIMIT);
        }
        out.extend_from_slice(data);
        return Ok(Info {
            compressed_size: data.len(),
            decompressed_size: data.len(),
        });
    };
    // The size has been checked against the input: it is at most 9 times as much.
    out.resize(plan.size, 0);
    out[..plan.stop].copy_from_slice(&data[..plan.stop]);
    if let Err(error) = decode(data, &plan, out) {
        out.clear();
        return Err(error);
    }
    Ok(Info {
        compressed_size: data.len(),
        decompressed_size: plan.size,
    })
}

/// Checks that `data` decompresses, without allocating or producing output.
pub fn measure(data: &[u8]) -> Result<Info> {
    let Some(plan) = plan(data, LIMIT)? else {
        if data.len() > LIMIT {
            return Err(OVER_LIMIT);
        }
        return Ok(Info {
            compressed_size: data.len(),
            decompressed_size: data.len(),
        });
    };
    decode(data, &plan, &mut Window([0; 8192]))?;
    Ok(Info {
        compressed_size: data.len(),
        decompressed_size: plan.size,
    })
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
