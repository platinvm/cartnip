//! What the GBA and DS BIOS compression schemes have in common: the 4-byte header, and the
//! plumbing that lets a decoder either produce output or just measure it.
//!
//! Use `cartnip-lz10`, `cartnip-lz11`, `cartnip-huffman` or `cartnip-rle` for one scheme, or `cartnip-cx` for any of them.
//!
//! # What was checked, and what was not
//!
//! Headers were compared with what ndspy 4.2.0 and nlzss11 1.10 write, including the extended size
//! of outputs from 16 MiB (nlzss11 only). The vectors were copied by hand from a run of the tools;
//! the scripts that repeat the run come with `cartnip-lz10` and `cartnip-lz11`. The sinks were compared with a byte-by-byte loop. The LZ
//! loop is checked through `cartnip-lz10` and `cartnip-lz11`, against the same two tools.
//!
//! Not checked: any real game file.
//!
//! # A size of 0 in the header
//!
//! The BIOS decoders (mGBA `src/gba/bios.c`, GBATEK) and ndspy's LZ10 read only the 24-bit size,
//! so for them 0 means an empty block. Only LZ11 has an extended size: nlzss11 1.10 reads a 32-bit
//! size after a zero one and refuses a header with nothing after it. This crate follows that for
//! LZ11, and for the other schemes it reads the extended size only if four more bytes are there;
//! otherwise the block is empty, as in the BIOS. That is a choice, not something a reference
//! settles: no independent writer of an extended size for LZ10, Huffman or RLE was found, and
//! the BIOS cannot produce outputs of 16 MiB or more. The price is that an empty block of
//! those schemes followed by four bytes of other data is read as having the size in those bytes.
//! Zero padding after it still gives an empty block. Huffman is the exception: its tree size
//! byte comes before any data, so an empty block is refused unless that byte is present.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{le, Error, Result};

/// Largest output produced without an explicit limit: 256 MiB.
pub const DEFAULT_LIMIT: usize = 256 << 20;

/// A compression scheme, as named by the first byte of the data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Scheme {
    /// LZ77 with matches of 3 to 18 bytes. Type `0x10`.
    Lz10,
    /// LZ77 with long matches, DS and 3DS only. Type `0x11`.
    Lz11,
    /// Huffman coding of 4-bit symbols. Type `0x24`.
    Huffman4,
    /// Huffman coding of 8-bit symbols. Type `0x28`.
    Huffman8,
    /// Run-length encoding. Type `0x30`.
    Rle,
}

/// What a compressed block says about itself, plus what was measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    /// The scheme in use.
    pub scheme: Scheme,
    /// Size of the block, header included.
    pub compressed_size: usize,
    /// Size of the output.
    pub decompressed_size: usize,
}

/// Reads the header of a block.
///
/// Returns the scheme, the size of the output, and where the payload starts: 4 bytes in, or 8
/// with an extended size. See the crate documentation for when a size of 0 has one.
pub fn header(data: &[u8]) -> Result<(Scheme, usize, usize)> {
    let head = data
        .get(..4)
        .ok_or(Error::Invalid("compressed data is too short"))?;
    let scheme = match head[0] {
        0x10 => Scheme::Lz10,
        0x11 => Scheme::Lz11,
        0x24 => Scheme::Huffman4,
        0x28 => Scheme::Huffman8,
        0x30 => Scheme::Rle,
        _ => return Err(Error::Invalid("unknown compression type")),
    };
    let size = (le::u32(head, 0) >> 8) as usize;
    if size != 0 {
        return Ok((scheme, size, 4));
    }
    // Outputs of 16 MiB and more store zero here and a 32-bit size after it.
    match data.get(4..8) {
        Some(ext) => Ok((scheme, le::u32(ext, 0) as usize, 8)),
        // nlzss11 refuses this for LZ11, where a zero size always has an extended size after it.
        None if scheme == Scheme::Lz11 => Err(Error::Invalid("compressed data is too short")),
        // ndspy reads it as an empty LZ10 block.
        None => Ok((scheme, 0, 4)),
    }
}

/// Where decoded bytes go. Measuring uses a sink that only counts.
pub trait Sink {
    /// Number of bytes produced so far.
    fn len(&self) -> usize;
    /// Whether nothing was produced yet.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Adds one byte.
    fn push(&mut self, byte: u8);
    /// Adds several bytes.
    fn extend(&mut self, bytes: &[u8]);
    /// Adds `n` copies of a byte.
    fn fill(&mut self, byte: u8, n: usize);
    /// Repeats `n` bytes starting `back` bytes before the end. `back` is at most `len()`.
    fn repeat(&mut self, back: usize, n: usize);
}

impl Sink for Vec<u8> {
    #[inline]
    fn len(&self) -> usize {
        self.len()
    }
    #[inline]
    fn push(&mut self, byte: u8) {
        self.push(byte);
    }
    #[inline]
    fn extend(&mut self, bytes: &[u8]) {
        self.extend_from_slice(bytes);
    }
    #[inline]
    fn fill(&mut self, byte: u8, n: usize) {
        self.resize(self.len() + n, byte);
    }
    #[inline]
    fn repeat(&mut self, back: usize, n: usize) {
        let start = self.len() - back;
        let mut left = n;
        // An overlapping match repeats its first `back` bytes; each pass doubles what is there.
        while left > 0 {
            let chunk = left.min(self.len() - start);
            self.extend_from_within(start..start + chunk);
            left -= chunk;
        }
    }
}

struct Counter(usize);

impl Sink for Counter {
    fn len(&self) -> usize {
        self.0
    }
    fn push(&mut self, _: u8) {
        self.0 += 1;
    }
    fn extend(&mut self, bytes: &[u8]) {
        self.0 += bytes.len();
    }
    fn fill(&mut self, _: u8, n: usize) {
        self.0 += n;
    }
    fn repeat(&mut self, _: usize, n: usize) {
        self.0 += n;
    }
}

/// A decoder for one or more schemes.
pub trait Decoder {
    /// Decodes the block in `data`, whose payload starts at `start`, until `out` holds `size`
    /// bytes. Returns where the block ends.
    fn decode(
        scheme: Scheme,
        data: &[u8],
        start: usize,
        size: usize,
        out: &mut impl Sink,
    ) -> Result<usize>;
}

fn run<D: Decoder>(data: &[u8], out: &mut impl Sink, limit: usize) -> Result<Info> {
    let (scheme, size, start) = header(data)?;
    if size > limit {
        return Err(Error::Unsupported("decompressed size is over the limit"));
    }
    let compressed_size = D::decode(scheme, data, start, size, out)?;
    Ok(Info {
        scheme,
        compressed_size,
        decompressed_size: size,
    })
}

/// Decompresses `data`. Anything after the compressed block is ignored.
pub fn decompress<D: Decoder>(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    decompress_into::<D>(data, &mut out, DEFAULT_LIMIT)?;
    Ok(out)
}

/// Decompresses `data` into `out`, replacing its contents but reusing its memory.
pub fn decompress_into<D: Decoder>(data: &[u8], out: &mut Vec<u8>, limit: usize) -> Result<Info> {
    out.clear();
    let (_, size, _) = header(data)?;
    // Reserve the declared size, but never more than the limit and never more than the larger of
    // 1 MiB and 8 times the input: a tiny corrupt input can claim 4 GiB. Output that really is
    // bigger than that only makes the vector grow as it is written.
    out.reserve(
        size.min(limit)
            .min(data.len().saturating_mul(8).max(1 << 20)),
    );
    run::<D>(data, out, limit)
}

/// Checks that `data` decompresses, without allocating or producing output.
pub fn measure<D: Decoder>(data: &[u8]) -> Result<Info> {
    run::<D>(data, &mut Counter(0), DEFAULT_LIMIT)
}

/// Defines the public functions every compression crate has, for the given [`Decoder`].
#[macro_export]
macro_rules! codec_api {
    ($decoder:ty) => {
        /// Decompresses `data`. Anything after the compressed block is ignored.
        pub fn decompress(data: &[u8]) -> $crate::__Result<$crate::__Vec<u8>> {
            $crate::decompress::<$decoder>(data)
        }

        /// Decompresses `data` into `out`, replacing its contents but reusing its memory.
        ///
        /// Fails if the output would be larger than `limit`.
        pub fn decompress_into(
            data: &[u8],
            out: &mut $crate::__Vec<u8>,
            limit: usize,
        ) -> $crate::__Result<$crate::Info> {
            $crate::decompress_into::<$decoder>(data, out, limit)
        }

        /// Checks that `data` decompresses, without allocating or producing output.
        pub fn measure(data: &[u8]) -> $crate::__Result<$crate::Info> {
            $crate::measure::<$decoder>(data)
        }
    };
}

#[doc(hidden)]
pub use alloc::vec::Vec as __Vec;
#[doc(hidden)]
pub use cartnip_core::Result as __Result;

/// The error for input that stops before the output is complete.
pub const TRUNCATED: Error = Error::Invalid("compressed data ends too early");

/// Returned by decoders for schemes they do not handle.
pub const WRONG_SCHEME: Error = Error::Invalid("data uses a different compression scheme");

/// Decodes LZ blocks. `read_match` reads the match at a position and returns its length, its
/// distance and the bytes it took. LZ10 and LZ11 differ only in that.
pub fn decode_lz(
    data: &[u8],
    mut pos: usize,
    size: usize,
    out: &mut impl Sink,
    read_match: impl Fn(&[u8], usize) -> Result<(usize, usize, usize)>,
) -> Result<usize> {
    while out.len() < size {
        let flags = *data.get(pos).ok_or(TRUNCATED)?;
        pos += 1;
        if flags == 0 && size - out.len() >= 8 {
            out.extend(data.get(pos..pos + 8).ok_or(TRUNCATED)?);
            pos += 8;
            continue;
        }
        for bit in (0..8).rev() {
            if out.len() == size {
                break;
            }
            if flags >> bit & 1 == 0 {
                out.push(*data.get(pos).ok_or(TRUNCATED)?);
                pos += 1;
                continue;
            }
            let (len, back, used) = read_match(data, pos)?;
            pos += used;
            if back > out.len() {
                return Err(Error::Invalid("LZ match starts before the output"));
            }
            // Some encoders let the last match run over the declared size.
            out.repeat(back, len.min(size - out.len()));
        }
    }
    Ok(pos)
}

/// Joins the two bytes that hold a 12-bit match distance.
#[inline]
#[must_use]
pub fn distance(high: u8, low: u8) -> usize {
    (usize::from(high & 0xF) << 8 | usize::from(low)) + 1
}

/// Borrows `N` bytes at `pos`.
#[inline]
pub fn take<const N: usize>(data: &[u8], pos: usize) -> Result<&[u8; N]> {
    data.get(pos..)
        .and_then(|rest| rest.first_chunk())
        .ok_or(TRUNCATED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_and_extended_sizes() {
        assert_eq!(header(&[0x10, 1, 2, 0]), Ok((Scheme::Lz10, 0x201, 4)));
        assert_eq!(
            header(&[0x11, 0, 0, 0, 0, 0, 0, 1]),
            Ok((Scheme::Lz11, 0x100_0000, 8))
        );
        assert!(header(&[0x12, 1, 0, 0]).is_err());
        assert!(header(&[0x10, 1, 0]).is_err());
    }

    #[test]
    fn overlapping_repeats() {
        let mut out = b"xab".to_vec();
        out.repeat(2, 5);
        assert_eq!(out, b"xabababa");
    }
}
