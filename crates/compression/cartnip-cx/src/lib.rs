//! Any of the GBA and DS BIOS compression schemes, told apart by their first byte.
//!
//! Named after the CX functions of Nintendo's SDKs. If you know the scheme, depend on its own
//! crate instead: `cartnip-lz10`, `cartnip-lz11`, `cartnip-huffman` or `cartnip-rle`. Backwards LZ (`cartnip-blz`) is not
//! included because its header is at the end and cannot be recognised.
//!
//! # What was checked, and what was not
//!
//! This crate only looks at the first byte and hands over to the crate for the scheme, so what was
//! compared with other tools is said there. Here, every test file of those four crates is read to the
//! same bytes, a first byte that names no scheme is an error, limits apply, and for cut and damaged
//! files (large ones sampled) the answer is the same as the crate for the scheme that the damaged
//! first byte names. Not checked: any real game file.
//!
//! ```
//! use cartnip_cx::CxExt;
//!
//! // A run of five `a`s, RLE-compressed.
//! let data = [0x30, 5, 0, 0, 0x82, b'a'];
//! assert_eq!(data.decompress()?, b"aaaaa");
//! # Ok::<(), cartnip_core::Error>(())
//! ```
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{Bytes, Result};
use cartnip_cx_common::{codec_api, Decoder, Sink};
pub use cartnip_cx_common::{header, Info, Scheme, DEFAULT_LIMIT};

/// The [`Decoder`] behind this crate's functions: picks the right one for each block.
#[derive(Debug, Clone, Copy)]
pub struct Cx;

impl Decoder for Cx {
    fn decode(
        scheme: Scheme,
        data: &[u8],
        start: usize,
        size: usize,
        out: &mut impl Sink,
    ) -> Result<usize> {
        match scheme {
            Scheme::Lz10 => cartnip_lz10::Lz10::decode(scheme, data, start, size, out),
            Scheme::Lz11 => cartnip_lz11::Lz11::decode(scheme, data, start, size, out),
            Scheme::Huffman4 | Scheme::Huffman8 => {
                cartnip_huffman::Huffman::decode(scheme, data, start, size, out)
            }
            Scheme::Rle => cartnip_rle::Rle::decode(scheme, data, start, size, out),
            _ => Err(cartnip_core::Error::Unsupported("compression scheme")),
        }
    }
}

codec_api!(Cx);

/// Adds [`decompress`](CxExt::decompress) to any bytes.
pub trait CxExt: Bytes {
    /// Decompresses these bytes, choosing the scheme from the first one.
    fn decompress(self) -> Result<Vec<u8>> {
        decompress(&self.read_all()?)
    }
}

impl<B: Bytes> CxExt for B {}
