//! Run-length encoding as built into the GBA and DS BIOS. Type byte `0x30`.
//!
//! # What was checked, and what was not
//!
//! No Python package reads or writes this scheme, so the files were written by a writer in
//! `tools/make_fixtures.py` that shares nothing with the decoder (text-like data, data that does
//! not compress, every run length from 3 to 130 and every literal length from 1 to 128). The
//! independent reader is the BIOS decoder of mGBA (`src/gba/bios.c`, run outside this repository):
//! it agrees on the test files, on thousands of random valid blocks, and on every damaged block
//! this crate accepts. Every cut and every damaged byte of the test files gives an error or a
//! bounded result, never a panic. Memory is reserved only in proportion to the input, whatever the
//! header claims.
//!
//! Not checked: any real game file, and writers other than ours. A block whose declared size is 0
//! is read with an extended size if four or more bytes follow, which the BIOS does not have.
#![no_std]

extern crate alloc;

use cartnip_core::Result;
pub use cartnip_cx_common::Info;
use cartnip_cx_common::{codec_api, Decoder, Scheme, Sink, TRUNCATED, WRONG_SCHEME};

/// The [`Decoder`] behind this crate's functions.
#[derive(Debug, Clone, Copy)]
pub struct Rle;

impl Decoder for Rle {
    fn decode(
        scheme: Scheme,
        data: &[u8],
        start: usize,
        size: usize,
        out: &mut impl Sink,
    ) -> Result<usize> {
        if scheme != Scheme::Rle {
            return Err(WRONG_SCHEME);
        }
        decode(data, start, size, out)
    }
}

codec_api!(Rle);

fn decode(data: &[u8], mut pos: usize, size: usize, out: &mut impl Sink) -> Result<usize> {
    while out.len() < size {
        let flag = *data.get(pos).ok_or(TRUNCATED)?;
        pos += 1;
        let left = size - out.len();
        if flag & 0x80 != 0 {
            let byte = *data.get(pos).ok_or(TRUNCATED)?;
            pos += 1;
            out.fill(byte, (usize::from(flag & 0x7F) + 3).min(left));
        } else {
            let n = (usize::from(flag) + 1).min(left);
            out.extend(data.get(pos..pos + n).ok_or(TRUNCATED)?);
            pos += n;
        }
    }
    Ok(pos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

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
    fn rle_runs_and_literals() {
        check(&[0x30, 7, 0, 0, 0x01, b'h', b'i', 0x82, b'!'], b"hi!!!!!");
    }

    #[test]
    fn limits_are_enforced() {
        let data = [0x30, 5, 0, 0, 0x82, b'a'];
        assert!(decompress_into(&data, &mut Vec::new(), 4).is_err());
        assert!(decompress_into(&data, &mut Vec::new(), 5).is_ok());
    }
}
