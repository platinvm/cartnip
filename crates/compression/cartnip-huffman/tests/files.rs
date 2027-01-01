//! `small.huff4` and `small.huff8` were written by `tools/make_fixtures.py`, with an encoder of its
//! own: no Python package writes Huffman blocks. They were decoded outside the repository by the
//! BIOS decoder of mGBA (see the pull request), which gave `small.bin` back.

use cartnip_cx_common::Scheme;
use cartnip_huffman::{decompress, decompress_into, measure, Huffman};

const SMALL: &[u8] = include_bytes!("../../../../testdata/small.bin");
const FILES: [(&str, &[u8], Scheme); 2] = [
    (
        "huff8",
        include_bytes!("../../../../testdata/small.huff8"),
        Scheme::Huffman8,
    ),
    (
        "huff4",
        include_bytes!("../../../../testdata/small.huff4"),
        Scheme::Huffman4,
    ),
];

#[test]
fn reads_what_the_bios_agrees_with() {
    for (name, packed, scheme) in FILES {
        assert!(decompress(packed).unwrap() == SMALL, "{name}");
        let info = measure(packed).unwrap();
        assert_eq!(info.scheme, scheme, "{name}");
        assert_eq!(info.decompressed_size, SMALL.len(), "{name}");
        assert_eq!(info.compressed_size, packed.len(), "{name}");
    }
}

#[test]
fn ignores_what_follows_the_block() {
    for (_, packed, _) in FILES {
        let mut data = packed.to_vec();
        data.extend_from_slice(&[0xAA; 37]);
        assert!(decompress(&data).unwrap() == SMALL);
    }
}

#[test]
fn small_vectors() {
    // Root with two leaves: 0 -> 'a', 1 -> 'b'. Bits 0110 from the top of the word.
    let eight = [0x28, 4, 0, 0, 1, 0xC0, b'a', b'b', 0, 0, 0, 0b0110_0000];
    assert_eq!(decompress(&eight).unwrap(), b"abba");
    // The same tree with 4-bit symbols 1 and 2: four symbols are two bytes, low nibble first.
    let four = [0x24, 2, 0, 0, 1, 0xC0, 1, 2, 0, 0, 0, 0b0110_0000];
    assert_eq!(decompress(&four).unwrap(), [0x21, 0x12]);
    // Three bytes are six symbols.
    let three = [0x24, 3, 0, 0, 1, 0xC0, 1, 2, 0, 0, 0, 0b0110_1000];
    assert_eq!(decompress(&three).unwrap(), [0x21, 0x12, 0x12]);
    // Nothing to produce: the tree is still read, the bit stream is not.
    // The zero size comes with the extended size, as in every header that has one.
    assert_eq!(
        decompress(&[0x28, 0, 0, 0, 0, 0, 0, 0, 0, 0xC0]).unwrap(),
        b""
    );
    assert!(decompress(&[0x28, 0, 0, 0, 0, 0, 0, 0, 0]).is_err());
}

#[test]
fn a_tree_that_leaves_itself_is_an_error() {
    // The root says its children are 0x3F pairs further on, past the end of the tree.
    let data = [0x28, 4, 0, 0, 1, 0x3F, 0, 0, 0, 0, 0, 0];
    assert!(decompress(&data).is_err());
    // A tree that never reaches a leaf before the bits run out.
    let looping = [0x28, 4, 0, 0, 1, 0x00, 0, 0, 0, 0, 0, 0];
    assert!(decompress(&looping).is_err());
}

#[test]
fn other_schemes_are_refused() {
    use cartnip_cx_common::Decoder;
    let mut out = Vec::new();
    let data = [0x30, 4, 0, 0, 0, 0, 0, 0];
    assert!(decompress(&data).is_err());
    assert!(Huffman::decode(Scheme::Rle, &data, 4, 4, &mut out).is_err());
}

/// Errors are fine; panics are not, and neither is more output than the header declares.
fn check(data: &[u8], out: &mut Vec<u8>) {
    const LIMIT: usize = 1 << 20;
    let result = decompress_into(data, out, LIMIT);
    if let Ok(info) = result {
        assert_eq!(out.len(), info.decompressed_size);
        assert!(info.compressed_size <= data.len());
        assert_eq!(measure(data), Ok(info));
    }
    assert!(out.len() <= LIMIT && out.capacity() <= 2 * LIMIT);
}

#[test]
fn damaged_files_never_panic() {
    let mut out = Vec::new();
    for (name, packed, _) in FILES {
        for end in 0..packed.len() {
            assert!(
                decompress_into(&packed[..end], &mut out, usize::MAX).is_err(),
                "{name}: accepted a cut at {end}"
            );
        }
        let mut data = packed.to_vec();
        for at in 0..data.len() {
            for value in [0, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
                let original = std::mem::replace(&mut data[at], value);
                check(&data, &mut out);
                data[at] = original;
            }
        }
    }
}

#[test]
fn a_huge_claim_over_a_tiny_file_costs_nothing() {
    // Claims 16 MiB - 1 and supplies a tree and one word.
    let data = [0x28, 0xFF, 0xFF, 0xFF, 0, 0xC0, 1, 2, 0, 0, 0, 0];
    assert!(decompress(&data).is_err());
    assert!(measure(&data).is_err());
    let mut out = Vec::new();
    assert!(decompress_into(&data, &mut out, usize::MAX).is_err());
    assert!(out.capacity() <= 2 << 20);
    // A 4 GiB claim in the extended size, over the default limit.
    let huge = [
        0x28, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 1, 0xC0, 1, 2, 0, 0, 0, 0,
    ];
    assert!(decompress(&huge).is_err());
    assert!(measure(&huge).is_err());
}

#[test]
fn every_short_input_is_an_error() {
    for len in 0..5 {
        assert!(decompress(&[0x28, 1, 0, 0, 0][..len]).is_err());
    }
}
