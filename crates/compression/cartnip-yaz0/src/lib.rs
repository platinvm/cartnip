//! Yaz0: LZ77 with a 16-byte header, used by Nintendo on the GameCube, Wii, Wii U and Switch
//! (`.szs` files are Yaz0-compressed archives). Magic `Yaz0`, followed by the size of the output
//! as a 32-bit big-endian number and 8 bytes that this crate does not read.
//!
//! The data is groups of eight: a flag byte, most significant bit first, then for each bit either
//! a literal byte (1) or a match (0) of two or three bytes. The first two hold a length of 2 to 17
//! in the high nibble, or 0 for a longer one, and a distance of 1 to 4096; a third byte then holds
//! the length minus 18, so up to 273. Unlike the BIOS formats of `cartnip-lz10`, a 1 bit is a
//! literal.
//!
//! # What was checked, and what was not
//!
//! Decoding was compared with files written by six encoders of the szs crate 0.3.7 (MIT, from
//! RiiStudio: `WorstCaseEncoding`, `MKW`, `MK8`, `LibYaz0`, `CTLib` and `Haroohie`), the yaz0 crate
//! 0.3.0 (MIT, two levels), oead 1.3.0 (`oead.yaz0`, levels 0, 7 and 9) and gclib (MIT, commit
//! dff7278, `Yaz0.compress`, in Python), all of which read the files back to the same bytes, on text-like data, runs that need the longest match, matches at
//! the greatest distance, data that does not compress and data of 0 and 1 byte. Cuts and damaged
//! bytes of those files (all of the first and last 40 bytes of each, and a spread of the rest; every
//! value of the header bytes of one block per input) give an error or a result of the declared
//! size, never a panic. Header sizes of any value, with any bytes after them, make this crate reserve
//! no more than the larger of 1 MiB and 8 times its input.
//!
//! Not checked: encoders other than those above. No real file was found: the Pokemon dumps of
//! three GBA, three DS and one 3DS game have no Yaz0 block (the few bytes that spell `Yaz0` in the
//! 3DS one are not blocks).
//!
//! # Where the sources differ
//!
//! * Bytes 8 to 15 of the header are "reserved" in most descriptions, but oead stores the
//!   alignment the data needs once decompressed in the first four (its `data_alignment`, checked
//!   here), and other tools are said to write other things. They are not read, so any value is
//!   accepted.
//! * Encoders differ in what they write after the last group: nothing, zeros, or a flag byte for
//!   an empty block. [`Info::compressed_size`] is where the decoding stopped, which is at the last
//!   byte it needed, so it can be smaller than the block in a file.
//! * Damaged data is treated differently by each reader, and only what they agree on was
//!   compared. A match that would run past the declared size is cut to it, as szs does; oead
//!   refuses it and the yaz0 crate panics. Data that ends early, and a match that starts before
//!   the output, are errors here and in oead; szs fills in zeros and the yaz0 crate panics.
//! * A declared size above the limit is [`Error::Unsupported`]: it may be valid.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{be, Error, Result};
pub use cartnip_cx_common::DEFAULT_LIMIT as LIMIT;
use cartnip_cx_common::{distance, take, Sink, TRUNCATED};

const MAGIC: &[u8; 4] = b"Yaz0";
const HEADER: usize = 16;

/// What a compressed block says about itself, plus what was measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    /// Bytes of the block that were read, header included. Anything after them is ignored.
    pub compressed_size: usize,
    /// Size of the output, as the header declares it.
    pub decompressed_size: usize,
}

/// Counts what would be produced. Matches are checked by the decoder before they get here.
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

/// Reads the header. Returns the size of the output.
fn header(data: &[u8], limit: usize) -> Result<usize> {
    let head: &[u8; HEADER] = data
        .first_chunk()
        .ok_or(Error::Invalid("compressed data is too short"))?;
    if head[..4] != *MAGIC {
        return Err(Error::BadMagic {
            expected: *MAGIC,
            found: cartnip_core::le::array(head, 0),
        });
    }
    let size = be::u32(head, 4) as usize;
    if size > limit {
        return Err(Error::Unsupported("decompressed size is over the limit"));
    }
    Ok(size)
}

/// Decodes until `out` holds `size` bytes. Returns where the block ends.
fn decode(data: &[u8], size: usize, out: &mut impl Sink) -> Result<usize> {
    let mut pos = HEADER;
    while out.len() < size {
        let flags = *data.get(pos).ok_or(TRUNCATED)?;
        pos += 1;
        for bit in (0..8).rev() {
            if out.len() == size {
                break;
            }
            if flags >> bit & 1 == 1 {
                out.push(*data.get(pos).ok_or(TRUNCATED)?);
                pos += 1;
                continue;
            }
            let pair: &[u8; 2] = take(data, pos)?;
            pos += 2;
            let back = distance(pair[0], pair[1]);
            let len = match pair[0] >> 4 {
                0 => {
                    let long = *data.get(pos).ok_or(TRUNCATED)?;
                    pos += 1;
                    usize::from(long) + 0x12
                }
                n => usize::from(n) + 2,
            };
            if back > out.len() {
                return Err(Error::Invalid("match starts before the output"));
            }
            out.repeat(back, len.min(size - out.len()));
        }
    }
    Ok(pos)
}

/// Decompresses `data`, which starts with the `Yaz0` header. Anything after the compressed block is
/// ignored.
pub fn decompress(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    decompress_into(data, &mut out, LIMIT)?;
    Ok(out)
}

/// Decompresses `data` into `out`, replacing its contents but reusing its memory.
///
/// Fails if the output would be larger than `limit`.
pub fn decompress_into(data: &[u8], out: &mut Vec<u8>, limit: usize) -> Result<Info> {
    out.clear();
    let size = header(data, limit)?;
    // A tiny corrupt input can claim 4 GiB: reserve what the input can plausibly give, and let
    // the vector grow if it really does.
    out.reserve(size.min(data.len().saturating_mul(8).max(1 << 20)));
    let compressed_size = decode(data, size, out)?;
    Ok(Info {
        compressed_size,
        decompressed_size: size,
    })
}

/// Checks that `data` decompresses, without allocating or producing output.
pub fn measure(data: &[u8]) -> Result<Info> {
    let size = header(data, LIMIT)?;
    let compressed_size = decode(data, size, &mut Counter(0))?;
    Ok(Info {
        compressed_size,
        decompressed_size: size,
    })
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use alloc::vec;

    fn block(size: u32, body: &[u8]) -> Vec<u8> {
        let mut data = b"Yaz0".to_vec();
        data.extend_from_slice(&size.to_be_bytes());
        data.extend_from_slice(&[0; 8]);
        data.extend_from_slice(body);
        data
    }

    #[test]
    fn literals_and_both_match_forms() {
        // 1 literal, then a 2-byte match (length 4, distance 1), then a 3-byte match (length 18).
        let data = block(
            1 + 4 + 18,
            &[0b1000_0000, b'x', 0x20, 0x00, 0x00, 0x00, 0x00],
        );
        assert_eq!(decompress(&data).unwrap(), vec![b'x'; 23]);
        assert_eq!(
            measure(&data),
            Ok(Info {
                compressed_size: data.len(),
                decompressed_size: 23
            })
        );
    }

    #[test]
    fn the_last_match_is_cut_to_the_size() {
        let data = block(3, &[0b1000_0000, b'a', 0x20, 0x00]);
        assert_eq!(decompress(&data).unwrap(), b"aaa");
    }

    #[test]
    fn empty_and_trailing_data() {
        assert_eq!(decompress(&block(0, &[])).unwrap(), b"");
        // Whatever follows the block is not read.
        let mut data = block(1, &[0x80, b'a']);
        data.extend_from_slice(&[0xFF; 7]);
        assert_eq!(measure(&data).unwrap().compressed_size, HEADER + 2);
        assert_eq!(decompress(&data).unwrap(), b"a");
    }

    #[test]
    fn refused() {
        let mut bad = block(1, &[0x80, b'a']);
        assert!(matches!(decompress(&bad[1..]), Err(Error::BadMagic { .. })));
        bad[0] = b'Y';
        bad[3] = b'1';
        assert!(matches!(decompress(&bad), Err(Error::BadMagic { .. })));
        // A match before the start of the output.
        assert!(decompress(&block(4, &[0x00, 0x20, 0x00])).is_err());
        // The limit, and nothing is produced.
        let mut out = vec![1, 2, 3];
        let big = block(100, &[]);
        assert!(matches!(
            decompress_into(&big, &mut out, 99),
            Err(Error::Unsupported(_))
        ));
        assert!(out.is_empty());
    }
}
