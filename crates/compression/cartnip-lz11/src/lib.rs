//! LZ11: LZ77 with long matches, used on DS and 3DS. Type byte `0x11`.
//!
//! # What was checked, and what was not
//!
//! Decoding was compared with files written by nlzss11 1.10 (text-like data, data that does not
//! compress). nlzss11 cannot write the 4-byte match form or a short extended size, so files with
//! every match form, distances up to 4096 and a 16 MiB output with the extended size and the longest
//! match (0x10110) were written by `tools/make_fixtures.py`, which keeps them only if nlzss11 reads
//! them to the same bytes. Every cut and every damaged byte gives an error or a bounded result,
//! never a panic. Memory is reserved only in proportion to the input, whatever the header claims.
//!
//! Not checked: encoders other than nlzss11's, and any real game file. A block whose declared size is
//! 0 is read with an extended size, which is what nlzss11 does.
#![no_std]

extern crate alloc;

use cartnip_core::Result;
pub use cartnip_cx_common::Info;
use cartnip_cx_common::{
    codec_api, decode_lz, distance, take, Decoder, Scheme, Sink, TRUNCATED, WRONG_SCHEME,
};

/// The [`Decoder`] behind this crate's functions.
#[derive(Debug, Clone, Copy)]
pub struct Lz11;

impl Decoder for Lz11 {
    fn decode(
        scheme: Scheme,
        data: &[u8],
        start: usize,
        size: usize,
        out: &mut impl Sink,
    ) -> Result<usize> {
        if scheme != Scheme::Lz11 {
            return Err(WRONG_SCHEME);
        }
        decode_lz(data, start, size, out, match11)
    }
}

codec_api!(Lz11);

/// Returns length, distance and bytes used.
#[inline]
fn match11(data: &[u8], pos: usize) -> Result<(usize, usize, usize)> {
    let first = *data.get(pos).ok_or(TRUNCATED)?;
    let low = usize::from(first & 0xF);
    match first >> 4 {
        0 => {
            let b: &[u8; 3] = take(data, pos)?;
            Ok((
                (low << 4 | usize::from(b[1] >> 4)) + 0x11,
                distance(b[1], b[2]),
                3,
            ))
        }
        1 => {
            let b: &[u8; 4] = take(data, pos)?;
            let len = low << 12 | usize::from(b[1]) << 4 | usize::from(b[2] >> 4);
            Ok((len + 0x111, distance(b[2], b[3]), 4))
        }
        n => {
            let b: &[u8; 2] = take(data, pos)?;
            Ok((usize::from(n) + 1, distance(b[0], b[1]), 2))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn check(data: &[u8], expected: &[u8]) {
        assert_eq!(decompress(data).unwrap(), expected);
        let info = measure(data).unwrap();
        assert_eq!(
            (info.compressed_size, info.decompressed_size),
            (data.len(), expected.len())
        );
        for end in 0..data.len() {
            assert!(decompress(&data[..end]).is_err(), "accepted a cut at {end}");
        }
    }

    #[test]
    fn lz11_all_match_lengths() {
        // 1 literal, 2-byte match (4), 3-byte match (0x11), 4-byte match (0x111).
        let size = 1 + 4 + 0x11 + 0x111;
        let data = [
            0x11,
            size as u8,
            (size >> 8) as u8,
            0,
            0b0111_0000,
            b'x',
            0x30,
            0,
            0,
            0,
            0,
            0x10,
            0,
            0,
            0,
        ];
        check(&data, &vec![b'x'; size]);
    }
}
