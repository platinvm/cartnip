//! The files were written by `tools/make_fixtures.py`, with a writer of its own: no Python package
//! handles this scheme. They were decoded outside the repository by the BIOS decoder of mGBA (see
//! the pull request), which gave the `.bin` files back.

use cartnip_cx_common::Scheme;
use cartnip_rle::{decompress, decompress_into, measure};

const FILES: [(&str, &[u8], &[u8]); 3] = [
    (
        "plain",
        include_bytes!("../../../../testdata/plain.bin"),
        include_bytes!("../../../../testdata/plain.rle"),
    ),
    (
        "noise",
        include_bytes!("../../../../testdata/noise.bin"),
        include_bytes!("../../../../testdata/noise.rle"),
    ),
    (
        "runs",
        include_bytes!("../../../../testdata/runs.bin"),
        include_bytes!("../../../../testdata/runs.rle"),
    ),
];

#[test]
fn reads_what_the_bios_agrees_with() {
    for (name, plain, packed) in FILES {
        assert!(decompress(packed).unwrap() == plain, "{name}");
        let info = measure(packed).unwrap();
        assert_eq!(info.scheme, Scheme::Rle, "{name}");
        assert_eq!(info.decompressed_size, plain.len(), "{name}");
        assert_eq!(info.compressed_size, packed.len(), "{name}");
    }
}

#[test]
fn ignores_what_follows_the_block() {
    for (_, plain, packed) in FILES {
        let mut data = packed.to_vec();
        data.extend_from_slice(&[0xAA; 37]);
        assert!(decompress(&data).unwrap() == plain);
    }
}

#[test]
fn the_last_token_may_run_over_the_size() {
    // The BIOS stops at the declared size in the middle of a run or of literals.
    assert_eq!(decompress(&[0x30, 2, 0, 0, 0x85, b'z']).unwrap(), b"zz");
    assert_eq!(
        decompress(&[0x30, 2, 0, 0, 0x03, b'a', b'b', b'c', b'd']).unwrap(),
        b"ab"
    );
    let info = measure(&[0x30, 2, 0, 0, 0x85, b'z', 0xFF]).unwrap();
    assert_eq!(info.compressed_size, 6);
}

#[test]
fn other_schemes_are_refused() {
    assert!(decompress(&[0x28, 3, 0, 0, 0x80, b'a']).is_err());
    assert!(decompress(&[0x10, 3, 0, 0, 0x80, b'a']).is_err());
}

#[test]
fn limits_are_enforced() {
    let mut out = Vec::new();
    assert!(decompress_into(FILES[0].2, &mut out, FILES[0].1.len() - 1).is_err());
    assert!(out.is_empty());
    assert!(decompress_into(FILES[0].2, &mut out, FILES[0].1.len()).is_ok());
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
            // Large files are sampled: every byte is damaged, in one of the four ways.
            let all = [0, 0xFF, data[at] ^ 0x80, data[at] ^ 1];
            let ways = if packed.len() > 2048 {
                &all[at % 4..][..1]
            } else {
                &all[..]
            };
            for &value in ways {
                let original = std::mem::replace(&mut data[at], value);
                check(&data, &mut out);
                data[at] = original;
            }
        }
    }
}

#[test]
fn a_huge_claim_over_a_tiny_file_costs_nothing() {
    // Claims 16 MiB - 1 and supplies one run of 130 bytes.
    let data = [0x30, 0xFF, 0xFF, 0xFF, 0xFF, b'a'];
    assert!(decompress(&data).is_err());
    assert!(measure(&data).is_err());
    let mut out = Vec::new();
    assert!(decompress_into(&data, &mut out, usize::MAX).is_err());
    assert!(out.capacity() <= 2 << 20);
    // A 4 GiB claim in the extended size, over the default limit.
    let huge = [0x30, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, b'a'];
    assert!(decompress(&huge).is_err());
    assert!(measure(&huge).is_err());
}

#[test]
fn short_inputs() {
    for len in 0..4 {
        assert!(decompress(&[0x30, 1, 0, 0][..len]).is_err());
    }
    assert!(decompress(&[0x30, 1, 0, 0]).is_err());
    assert_eq!(decompress(&[0x30, 0, 0, 0]).unwrap(), b"");
}
