//! The files were compressed by ndspy 4.2.0 (`ndspy.codeCompression`, see `tools/make_fixtures.py`),
//! which also reads them back, and so does pyctr 0.7.6 (`decompress_code`, for 3DS `.code`) for all
//! of them but `noise.blz`, which ndspy stores as it is, with a footer that says so.

use cartnip_blz::{decompress, decompress_into, measure, Info};

const PLAIN: &[u8] = include_bytes!("../../../../testdata/plain.bin");
const FAR: &[u8] = include_bytes!("../../../../testdata/far.bin");
const PLAIN_BLZ: &[u8] = include_bytes!("../../../../testdata/plain.blz");
const FAR_BLZ: &[u8] = include_bytes!("../../../../testdata/far.blz");
const ZEROS_BLZ: &[u8] = include_bytes!("../../../../testdata/zeros.blz");
const PREFIX_BLZ: &[u8] = include_bytes!("../../../../testdata/prefix.blz");
const NOISE_BLZ: &[u8] = include_bytes!("../../../../testdata/noise.blz");

/// Compressed files and what they decompress to.
fn files() -> Vec<(&'static str, &'static [u8], Vec<u8>)> {
    let mut prefixed = PREFIX_BLZ[..100].to_vec();
    prefixed.extend_from_slice(PLAIN);
    vec![
        ("plain", PLAIN_BLZ, PLAIN.to_vec()),
        ("far", FAR_BLZ, FAR.to_vec()),
        ("zeros", ZEROS_BLZ, vec![0; 5000]),
        ("prefix", PREFIX_BLZ, prefixed),
        // Stored: the footer is part of what ndspy returns.
        ("noise", NOISE_BLZ, NOISE_BLZ.to_vec()),
    ]
}

#[test]
fn reads_what_ndspy_and_pyctr_agree_with() {
    for (name, packed, plain) in files() {
        assert!(decompress(packed).unwrap() == plain, "{name}");
        // `measure` decodes through a window and says the same, and so does `decompress_into`.
        let info = Info {
            compressed_size: packed.len(),
            decompressed_size: plain.len(),
        };
        assert_eq!(measure(packed).unwrap(), info, "{name}");
        let mut out = vec![1, 2, 3];
        assert_eq!(
            decompress_into(packed, &mut out, plain.len()).unwrap(),
            info
        );
        assert!(out == plain, "{name}");
        // One byte less than the output is over the limit, and leaves nothing behind.
        assert!(decompress_into(packed, &mut out, plain.len() - 1).is_err());
        assert!(out.is_empty());
    }
}

#[test]
fn a_footer_that_says_not_compressed_gives_a_copy() {
    assert_eq!(decompress(&[0; 8]).unwrap(), [0; 8]);
    let info = measure(&[0; 8]).unwrap();
    assert_eq!((info.compressed_size, info.decompressed_size), (8, 8));
    assert_eq!(decompress(&[9, 0, 0, 0, 0, 0, 0, 0]).unwrap().len(), 8);
}

#[test]
fn the_uncompressed_beginning_is_kept() {
    // Taking bytes off the front of the part that is not compressed leaves a valid file.
    for skip in 0..100 {
        let out = decompress(&PREFIX_BLZ[skip..]).unwrap();
        assert_eq!(out.len(), 100 - skip + PLAIN.len());
        assert!(out[..100 - skip] == PREFIX_BLZ[skip..100]);
        assert!(out[100 - skip..] == *PLAIN);
    }
}

/// Errors are fine; panics are not, and neither is more output than the format can expand to: a
/// match makes at most 18 bytes from 2, plus a flag byte for every eight.
fn check(data: &[u8]) {
    let measured = measure(data);
    if let Ok(out) = decompress(data) {
        assert!(out.len() <= 9 * data.len());
        assert_eq!(measured.unwrap().decompressed_size, out.len());
    } else {
        assert!(measured.is_err());
    }
}

#[test]
fn cut_and_damaged_files_never_panic() {
    for (name, packed, _) in files() {
        for end in 0..packed.len() {
            check(&packed[..end]);
        }
        for start in 0..packed.len() {
            check(&packed[start..]);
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
                check(&data);
                data[at] = original;
            }
        }
        // Without the part that is stored, nothing is left to decode: these are errors.
        if name != "prefix" && name != "noise" {
            for start in 1..packed.len() {
                assert!(decompress(&packed[start..]).is_err(), "{name}: {start}");
            }
        }
    }
}

#[test]
fn a_huge_claim_over_a_tiny_file_costs_nothing() {
    // Says 16 MiB - 1 come out of 16 bytes, and 4 GiB - 1.
    for extra in [0x00FF_FFFFu32, 0xFFFF_FFFF, 0x0FFF_FFFF] {
        let mut data = vec![0xAA; 8];
        data.extend_from_slice(&(16u32 | 8 << 24).to_le_bytes());
        data.extend_from_slice(&extra.to_le_bytes());
        assert!(decompress(&data).is_err(), "{extra:#x}");
    }
    // A footer that is longer than what it says was compressed, or starts before the file.
    assert!(decompress(&[0, 0, 0, 0, 8, 0, 0, 9, 1, 0, 0, 0]).is_err());
    assert!(decompress(&[0, 0, 0, 0, 20, 0, 0, 7, 1, 0, 0, 0]).is_err());
    assert!(decompress(&[1, 2, 3, 4, 5, 6, 7]).is_err());
}

#[test]
fn a_match_before_the_end_of_the_output_is_an_error() {
    // Flags 1, then a match of 3 bytes 3 back, but nothing has been produced yet.
    let mut data = vec![0x00, 0x00, 0b1000_0000];
    data.extend_from_slice(&(11u32 | 8 << 24).to_le_bytes());
    data.extend_from_slice(&3u32.to_le_bytes());
    assert!(decompress(&data).is_err());
}
