//! `plain.lz11` and `noise.lz11` were compressed by nlzss11 1.10, see `tools/make_fixtures.py`.
//! nlzss11 never writes the 4-byte match form or the extended size below 16 MiB, so `forms.lz11`
//! and `long.lz11` were written by the script itself. The independent part is the reader: the
//! script only keeps them if nlzss11 decodes them to the same bytes that are expected here.

use cartnip_lz11::{decompress, decompress_into, measure};

const FILES: [(&str, &[u8], &[u8]); 3] = [
    (
        "plain",
        include_bytes!("../../../../testdata/plain.bin"),
        include_bytes!("../../../../testdata/plain.lz11"),
    ),
    (
        "noise",
        include_bytes!("../../../../testdata/noise.bin"),
        include_bytes!("../../../../testdata/noise.lz11"),
    ),
    (
        "forms",
        include_bytes!("../../../../testdata/forms.bin"),
        include_bytes!("../../../../testdata/forms.lz11"),
    ),
];
const LONG: &[u8] = include_bytes!("../../../../testdata/long.lz11");

#[test]
fn reads_what_nlzss11_agrees_with() {
    for (name, plain, packed) in FILES {
        assert!(decompress(packed).unwrap() == plain, "{name}");
        let info = measure(packed).unwrap();
        assert_eq!(info.decompressed_size, plain.len(), "{name}");
        assert_eq!(info.compressed_size, packed.len(), "{name}");
    }
}

#[test]
fn extended_size_and_longest_match() {
    // 16 MiB and one byte of "a": extended header, matches of 0x10110 bytes, a short last one.
    let total = 0x100_0001;
    let info = measure(LONG).unwrap();
    assert_eq!(
        (info.decompressed_size, info.compressed_size),
        (total, LONG.len())
    );
    let out = decompress(LONG).unwrap();
    assert!(out.len() == total && out.iter().all(|&b| b == b'a'));
    // The limit applies to the extended size too.
    let mut out = Vec::new();
    assert!(decompress_into(LONG, &mut out, total - 1).is_err());
    assert!(out.is_empty());
    assert_eq!(decompress_into(LONG, &mut out, total).unwrap(), info);
}

#[test]
fn ignores_what_follows_the_block() {
    for (_, plain, packed) in FILES {
        let mut data = packed.to_vec();
        data.extend_from_slice(&[0xAA; 37]);
        assert!(decompress(&data).unwrap() == plain);
    }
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
    for (name, _, packed) in FILES {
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
fn damaged_long_file_is_bounded() {
    // Every cut is an error, found without producing 16 MiB: measure only counts.
    for end in 0..LONG.len() {
        assert!(measure(&LONG[..end]).is_err(), "accepted a cut at {end}");
    }
    // Each byte damaged, checked with a small limit, which refuses it before any work unless the
    // size still fits.
    let mut out = Vec::new();
    let mut data = LONG.to_vec();
    for at in 0..data.len() {
        for value in [0, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
            let original = std::mem::replace(&mut data[at], value);
            check(&data, &mut out);
            data[at] = original;
        }
    }
}

#[test]
fn a_huge_claim_over_a_tiny_file_costs_nothing() {
    // Claims 16 MiB - 1 and supplies a single literal byte.
    let data = [0x11, 0xFF, 0xFF, 0xFF, 0x80, 0x00];
    assert!(decompress(&data).is_err());
    assert!(measure(&data).is_err());
    let mut out = Vec::new();
    assert!(decompress_into(&data, &mut out, usize::MAX).is_err());
    assert!(out.capacity() <= 2 << 20);
    // A 4 GiB claim in the extended size, over the default limit.
    let huge = [0x11, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];
    assert!(decompress(&huge).is_err());
    assert!(measure(&huge).is_err());
    // Another scheme is refused.
    assert!(decompress(&[0x10, 0, 0, 0]).is_err());
}

#[test]
fn every_short_input_is_an_error_or_empty() {
    let mut out = Vec::new();
    // nlzss11 refuses a zero size without the extended size after it.
    for len in 0..8 {
        assert!(decompress_into(&vec![0x11; len][..], &mut out, 1 << 10).is_err());
        assert!(decompress(&[0x11, 0, 0, 0, 0, 0, 0, 0][..len]).is_err());
    }
    assert_eq!(decompress(&[0x11, 0, 0, 0, 0, 0, 0, 0]).unwrap(), b"");
}
