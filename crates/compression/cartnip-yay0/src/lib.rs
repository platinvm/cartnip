//! Yay0 (also called SZP): the Yaz0 scheme with its three kinds of data kept in separate tables,
//! used on the Nintendo 64 and the GameCube. Magic `Yay0`, then three 32-bit big-endian numbers: the
//! size of the output, where the link table starts, and where the table of literal and length bytes
//! starts. The flag words start right after the header, at 16.
//!
//! Each flag word is 32 bits, most significant first: a 1 is a literal, taken from the byte table; a
//! 0 is a match, taken from the link table as a 16-bit big-endian number. The link's top nibble is
//! the length minus 2, or 0 for a longer one whose length minus 18 is the next byte of the byte
//! table, and the rest is the distance minus 1, up to 4096.
//!
//! # What was checked, and what was not
//!
//! Decoding was compared with files written by the six encoders of the szs crate 0.3.7 (MIT, from
//! RiiStudio: `WorstCaseEncoding`, `MKW`, `MK8`, `LibYaz0`, `CTLib` and `Haroohie`, whose Yay0
//! writer converts their Yaz0 output) and by the Python encoder of gclib (MIT, commit dff7278,
//! `Yay0.compress`), an implementation of its own. The szs reader and gclib's read every file
//! back to the same bytes. The inputs were text-like data, runs that need the longest match,
//! matches at the greatest distance, data that does not compress and data of 0 and 1 byte. Cuts and
//! damaged bytes of those files (all of the first and last 40 bytes of each, and a spread of the
//! rest; every value of the header bytes of one block per input) give an error or a result of the
//! declared size, never a panic. Header sizes and offsets of any value, together, make this crate
//! reserve no more than the larger of 1 MiB and 8 times its input.
//!
//! The szs encoders give the same Yay0 for many inputs, and so does gclib's, so what differs
//! between encoders was only partly exercised. The layout is always flags, links, bytes in that order.
//!
//! Not checked: encoders other than those of szs and gclib, and any real file. None was found: the Pokemon
//! dumps of three GBA, three DS and one 3DS game hold no Yay0 block (the few bytes that spell
//! `Yay0` in the 3DS one are not blocks).
//!
//! # Where the sources differ
//!
//! * The three tables are read as the header says, and may overlap or have gaps: only
//!   [`Info::compressed_size`] shows it. The flag words are not checked to stop before the link
//!   table. An offset inside the header, or after the end of the data, is an error.
//! * [`Info::compressed_size`] is the end of the furthest table, as far as it was read, which is
//!   the chunk table for the files of the szs encoders. Padding after it is not counted.
//! * Damaged data is treated differently by each reader, and only what they agree on was
//!   compared. Like `cartnip-yaz0`, this crate cuts a match that would run past the declared size
//!   to it (gclib's decoder writes all of it, and the szs decoder panics), and refuses data that
//!   ends early or a match that starts before the output (both readers fail or panic).
//! * A declared size above the limit is [`Error::Unsupported`]: it may be valid.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{be, Error, Result};
pub use cartnip_cx_common::DEFAULT_LIMIT as LIMIT;
use cartnip_cx_common::{distance, take, Sink, TRUNCATED};

const MAGIC: &[u8; 4] = b"Yay0";
const HEADER: usize = 16;

/// What a compressed block says about itself, plus what was measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    /// The end of the furthest table, as far as it was read, header included. Anything after it
    /// is ignored.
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

/// What the header says, checked against the input.
struct Header {
    size: usize,
    links: usize,
    bytes: usize,
}

fn header(data: &[u8], limit: usize) -> Result<Header> {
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
    let (links, bytes) = (be::u32(head, 8) as usize, be::u32(head, 12) as usize);
    for offset in [links, bytes] {
        if !(HEADER..=data.len()).contains(&offset) {
            return Err(Error::Invalid("a table starts outside the data"));
        }
    }
    if size > limit {
        return Err(Error::Unsupported("decompressed size is over the limit"));
    }
    Ok(Header { size, links, bytes })
}

/// Decodes until `out` holds the declared size. Returns where the furthest table ends.
fn decode(data: &[u8], head: &Header, out: &mut impl Sink) -> Result<usize> {
    let Header {
        size,
        mut links,
        mut bytes,
    } = *head;
    let mut flags = HEADER;
    let mut word = 0u32;
    let mut left = 0;
    while out.len() < size {
        if left == 0 {
            let next: &[u8; 4] = take(data, flags)?;
            word = be::u32(next, 0);
            flags += 4;
            left = 32;
        }
        left -= 1;
        let literal = word & 0x8000_0000 != 0;
        word <<= 1;
        if literal {
            out.push(*data.get(bytes).ok_or(TRUNCATED)?);
            bytes += 1;
            continue;
        }
        let link: &[u8; 2] = take(data, links)?;
        links += 2;
        let back = distance(link[0], link[1]);
        let len = match link[0] >> 4 {
            0 => {
                let long = *data.get(bytes).ok_or(TRUNCATED)?;
                bytes += 1;
                usize::from(long) + 0x12
            }
            n => usize::from(n) + 2,
        };
        if back > out.len() {
            return Err(Error::Invalid("match starts before the output"));
        }
        out.repeat(back, len.min(size - out.len()));
    }
    // A table that was not used ends nowhere: only the ones that were read count.
    let used = |at: usize, start: usize| if at > start { at } else { 0 };
    Ok(flags
        .max(used(links, head.links))
        .max(used(bytes, head.bytes)))
}

/// Decompresses `data`, which starts with the `Yay0` header. Anything after the compressed block is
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
    let head = header(data, limit)?;
    // A tiny corrupt input can claim 4 GiB: reserve what the input can plausibly give, and let
    // the vector grow if it really does.
    out.reserve(head.size.min(data.len().saturating_mul(8).max(1 << 20)));
    let compressed_size = decode(data, &head, out)?;
    Ok(Info {
        compressed_size,
        decompressed_size: head.size,
    })
}

/// Checks that `data` decompresses, without allocating or producing output.
pub fn measure(data: &[u8]) -> Result<Info> {
    let head = header(data, LIMIT)?;
    let compressed_size = decode(data, &head, &mut Counter(0))?;
    Ok(Info {
        compressed_size,
        decompressed_size: head.size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    /// A block with the tables in the usual order.
    fn block(size: u32, flags: &[u32], links: &[u16], bytes: &[u8]) -> Vec<u8> {
        let link_at = 16 + 4 * flags.len();
        let byte_at = link_at + 2 * links.len();
        let mut data = b"Yay0".to_vec();
        for n in [size, link_at as u32, byte_at as u32] {
            data.extend_from_slice(&n.to_be_bytes());
        }
        for f in flags {
            data.extend_from_slice(&f.to_be_bytes());
        }
        for l in links {
            data.extend_from_slice(&l.to_be_bytes());
        }
        data.extend_from_slice(bytes);
        data
    }

    #[test]
    fn literals_and_both_match_forms() {
        // A literal, a match of 4 at distance 1 (nibble 2), a match of 18 (nibble 0, byte 0).
        let data = block(1 + 4 + 18, &[0x8000_0000], &[0x2000, 0x0000], b"x\0");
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
    fn the_last_match_is_cut_and_empty_is_empty() {
        let data = block(3, &[0x8000_0000], &[0x2000], b"a");
        assert_eq!(decompress(&data).unwrap(), b"aaa");
        assert_eq!(decompress(&block(0, &[], &[], &[])).unwrap(), b"");
    }

    #[test]
    fn tables_can_be_in_any_order() {
        // The link table after the byte table: the header says where each is.
        let mut data = block(5, &[0x8000_0000], &[0x3000], b"q");
        // flag word at 16..20, links at 20..22, bytes at 22: swap their places.
        data[8..12].copy_from_slice(&21u32.to_be_bytes());
        data[12..16].copy_from_slice(&20u32.to_be_bytes());
        data[20] = b'q';
        data[21..23].copy_from_slice(&0x3000u16.to_be_bytes());
        assert_eq!(decompress(&data).unwrap(), b"qqqqq");
        assert_eq!(measure(&data).unwrap().compressed_size, 23);
    }

    #[test]
    fn refused() {
        let good = block(1, &[0x8000_0000], &[], b"a");
        assert!(matches!(
            decompress(&good[1..]),
            Err(Error::BadMagic { .. })
        ));
        for (at, value) in [(11, 15u8), (15, 15), (11, 0xFF), (15, 0xFF), (8, 1)] {
            let mut bad = good.clone();
            bad[at] = value;
            assert!(decompress(&bad).is_err(), "{at} {value}");
        }
        // A match before the start of the output.
        assert!(decompress(&block(4, &[0], &[0x2000], &[])).is_err());
        let mut out = vec![1, 2, 3];
        assert!(matches!(
            decompress_into(&block(100, &[], &[], &[]), &mut out, 99),
            Err(Error::Unsupported(_))
        ));
        assert!(out.is_empty());
    }
}
