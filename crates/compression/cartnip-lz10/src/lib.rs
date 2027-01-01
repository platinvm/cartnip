//! LZ10: the LZ77 variant built into the GBA and DS BIOS. Type byte `0x10`, matches of 3 to 18 bytes.
//!
//! # What was checked, and what was not
//!
//! Decoding was compared with files written by ndspy 4.2.0 (plain text-like data, data that does not
//! compress, a match at the largest distance of 4096), and every cut and every damaged byte of
//! them gives an error or a bounded result, never a panic. Memory is reserved only in proportion
//! to the input, whatever the header claims.
//!
//! Not checked: outputs of 16 MiB and more (the extended size has no independent LZ10 writer:
//! ndspy cannot write it), encoders other than ndspy's, and any real game file. A block whose
//! declared size is 0 but that is followed by four or more bytes is read as having an extended size.
#![no_std]

extern crate alloc;

use cartnip_core::Result;
pub use cartnip_cx_common::Info;
use cartnip_cx_common::{
    codec_api, decode_lz, distance, take, Decoder, Scheme, Sink, WRONG_SCHEME,
};

/// The [`Decoder`] behind this crate's functions.
#[derive(Debug, Clone, Copy)]
pub struct Lz10;

impl Decoder for Lz10 {
    fn decode(
        scheme: Scheme,
        data: &[u8],
        start: usize,
        size: usize,
        out: &mut impl Sink,
    ) -> Result<usize> {
        if scheme != Scheme::Lz10 {
            return Err(WRONG_SCHEME);
        }
        decode_lz(data, start, size, out, match10)
    }
}

codec_api!(Lz10);

/// Returns length, distance and bytes used.
#[inline]
fn match10(data: &[u8], pos: usize) -> Result<(usize, usize, usize)> {
    let b: &[u8; 2] = take(data, pos)?;
    Ok((usize::from(b[0] >> 4) + 3, distance(b[0], b[1]), 2))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn lz10_literals_and_overlapping_match() {
        // "ab", then 6 bytes from 2 back.
        check(
            &[0x10, 8, 0, 0, 0b0010_0000, b'a', b'b', 0x30, 0x01],
            b"abababab",
        );
    }

    #[test]
    fn match_before_start_is_rejected() {
        assert!(decompress(&[0x10, 8, 0, 0, 0x80, 0x00, 0x05]).is_err());
    }
}
