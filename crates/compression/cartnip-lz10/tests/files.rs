//! The `.lz10` files were compressed by ndspy 4.2.0, see `tools/make_fixtures.py`, which also
//! makes ndspy read them back. The decoder is therefore compared with ndspy's encoder, and the
//! files cover matches at many distances, overlapping matches, the largest distance (4096), and
//! data that does not compress at all.

use cartnip_lz10::{decompress, decompress_into, measure};

const FILES: [(&str, &[u8], &[u8]); 3] = [
    (
        "plain",
        include_bytes!("../../../../testdata/plain.bin"),
        include_bytes!("../../../../testdata/plain.lz10"),
    ),
    (
        "noise",
        include_bytes!("../../../../testdata/noise.bin"),
        include_bytes!("../../../../testdata/noise.lz10"),
    ),
    (
        "far",
        include_bytes!("../../../../testdata/far.bin"),
        include_bytes!("../../../../testdata/far.lz10"),
    ),
];

#[test]
fn reads_what_ndspy_wrote() {
    for (name, plain, packed) in FILES {
        assert!(decompress(packed).unwrap() == plain, "{name}");
        let info = measure(packed).unwrap();
        assert_eq!(info.decompressed_size, plain.len(), "{name}");
        // ndspy pads the file with a few zero bytes.
        let rest = &packed[info.compressed_size..];
        assert!(rest.len() < 8 && rest.iter().all(|&b| b == 0), "{name}");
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
        let block = measure(packed).unwrap().compressed_size;
        for end in 0..block {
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
    // Claims 16 MiB - 1 and supplies a single literal byte; the limit is the default of 256 MiB.
    let data = [0x10, 0xFF, 0xFF, 0xFF, 0x80, 0x00];
    assert!(decompress(&data).is_err());
    assert!(measure(&data).is_err());
    let mut out = Vec::new();
    assert!(decompress_into(&data, &mut out, usize::MAX).is_err());
    assert!(out.capacity() <= 2 << 20);
    // Over the caller's limit: refused before any output is made.
    let big = [0x10, 0, 0, 1, 0, 0];
    assert!(decompress_into(&big, &mut out, 1 << 16).is_err());
    assert!(out.is_empty());
    // Another scheme is refused.
    assert!(decompress(&[0x11, 0, 0, 0]).is_err());
}

#[test]
fn every_short_input_is_an_error_or_empty() {
    let mut out = Vec::new();
    for len in 0..3 {
        assert!(decompress_into(&vec![0x10; len], &mut out, 1 << 10).is_err());
    }
    assert_eq!(decompress(&[0x10, 0, 0, 0]).unwrap(), b"");
}
