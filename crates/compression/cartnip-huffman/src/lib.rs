//! Huffman coding as built into the GBA and DS BIOS. Type bytes `0x24` (4-bit symbols) and `0x28` (8-bit).
//!
//! # What was checked, and what was not
//!
//! No Python package reads or writes this scheme, so the files were written by an encoder in
//! `tools/make_fixtures.py` that shares nothing with the decoder. The independent reader is the BIOS
//! decoder of mGBA (`src/gba/bios.c`, run outside this repository): it agrees on the test files, on
//! thousands of random valid blocks, and on every damaged block this crate accepts. Every cut and
//! every damaged byte of the test files gives an error or a bounded result, never a panic. Memory is
//! reserved only in proportion to the input, whatever the header claims.
//!
//! Not checked: any real game file, and trees made by the encoders of real tools (the test encoder
//! writes the tree breadth first). Where the BIOS writes whole words, this crate stops at the
//! declared size. A block whose declared size is 0 is read with an extended size if four or more
//! bytes follow, which the BIOS does not have.
#![no_std]

extern crate alloc;

use cartnip_core::{Error, Result};
pub use cartnip_cx_common::Info;
use cartnip_cx_common::{codec_api, Decoder, Scheme, Sink, TRUNCATED, WRONG_SCHEME};

/// The [`Decoder`] behind this crate's functions.
#[derive(Debug, Clone, Copy)]
pub struct Huffman;

impl Decoder for Huffman {
    fn decode(
        scheme: Scheme,
        data: &[u8],
        start: usize,
        size: usize,
        out: &mut impl Sink,
    ) -> Result<usize> {
        let bits = match scheme {
            Scheme::Huffman4 => 4,
            Scheme::Huffman8 => 8,
            _ => return Err(WRONG_SCHEME),
        };
        decode(data, start, size, bits, out)
    }
}

codec_api!(Huffman);

fn decode(data: &[u8], start: usize, size: usize, bits: u32, out: &mut impl Sink) -> Result<usize> {
    let tree_len = (usize::from(*data.get(start).ok_or(TRUNCATED)?) + 1) * 2;
    let tree = data.get(start..start + tree_len).ok_or(TRUNCATED)?;
    let mut pos = start + tree_len;
    // The root is right after the size byte. Child offsets count pairs of nodes from the
    // current node's own pair, so working relative to the size byte keeps the parity right.
    let mut node = 1;
    let mut half = None;
    while out.len() < size {
        let word = data.get(pos..pos + 4).ok_or(TRUNCATED)?;
        let word = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
        pos += 4;
        for shift in (0..32).rev() {
            let bit = (word >> shift & 1) as usize;
            let value = tree[node];
            let child = (node & !1) + usize::from(value & 0x3F) * 2 + 2 + bit;
            let symbol = *tree
                .get(child)
                .ok_or(Error::Invalid("Huffman tree points outside itself"))?;
            if value & (0x80 >> bit) == 0 {
                node = child;
                continue;
            }
            node = 1;
            if bits == 8 {
                out.push(symbol);
            } else if let Some(low) = half.take() {
                out.push(low | symbol << 4);
            } else {
                half = Some(symbol & 0xF);
            }
            if out.len() == size {
                break;
            }
        }
    }
    Ok(pos)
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
    fn huffman8_two_symbols() {
        // Root with two leaves: 0 -> 'a', 1 -> 'b'. Bits 0110 from the top of the word.
        check(
            &[0x28, 4, 0, 0, 1, 0xC0, b'a', b'b', 0, 0, 0, 0b0110_0000],
            b"abba",
        );
    }
}
