//! Every fixture of `cartnip-lz10`, `cartnip-lz11`, `cartnip-huffman` and `cartnip-rle` goes through
//! `cartnip-cx`. Where they came from, and what they were compared with, is said in those crates'
//! tests. What is checked here is the dispatch: the right scheme for each first byte, and the same
//! answer as the crate for that scheme, for whole, cut and damaged files alike.

use cartnip_cx::{decompress, decompress_into, measure, CxExt, Scheme};

macro_rules! file {
    ($name:literal) => {
        include_bytes!(concat!("../../../../testdata/", $name))
    };
}

type Decode = fn(&[u8], &mut Vec<u8>, usize) -> cartnip_core::Result<cartnip_cx::Info>;

/// Scheme, name, compressed and plain.
fn files() -> Vec<(Scheme, &'static str, &'static [u8], &'static [u8])> {
    use Scheme::*;
    vec![
        (Lz10, "plain.lz10", file!("plain.lz10"), file!("plain.bin")),
        (Lz10, "noise.lz10", file!("noise.lz10"), file!("noise.bin")),
        (Lz10, "far.lz10", file!("far.lz10"), file!("far.bin")),
        (Lz11, "plain.lz11", file!("plain.lz11"), file!("plain.bin")),
        (Lz11, "noise.lz11", file!("noise.lz11"), file!("noise.bin")),
        (Lz11, "forms.lz11", file!("forms.lz11"), file!("forms.bin")),
        (
            Huffman8,
            "small.huff8",
            file!("small.huff8"),
            file!("small.bin"),
        ),
        (
            Huffman4,
            "small.huff4",
            file!("small.huff4"),
            file!("small.bin"),
        ),
        (Rle, "plain.rle", file!("plain.rle"), file!("plain.bin")),
        (Rle, "noise.rle", file!("noise.rle"), file!("noise.bin")),
        (Rle, "runs.rle", file!("runs.rle"), file!("runs.bin")),
    ]
}

#[test]
fn picks_the_scheme_from_the_first_byte() {
    for (scheme, name, packed, plain) in files() {
        assert!(decompress(packed).unwrap() == plain, "{name}");
        let info = measure(packed).unwrap();
        assert_eq!(info.scheme, scheme, "{name}");
        assert_eq!(info.decompressed_size, plain.len(), "{name}");
        // ndspy pads its LZ10 files with a few zero bytes.
        let rest = &packed[info.compressed_size..];
        assert!(rest.len() < 8 && rest.iter().all(|&b| b == 0), "{name}");
        // The trait does the same on anything that is bytes.
        assert!(packed.decompress().unwrap() == plain, "{name}");
    }
}

/// A header whose 24-bit size is 0, with zeros after it, for every total length. The BIOS (mGBA
/// `bios.c`, GBATEK) and ndspy read only the 24-bit size, so the block is empty. Here a zero size
/// is followed by a 32-bit size if four more bytes are there, which is what LZ11 writers do.
/// LZ11 without it is refused, as in nlzss11. A Huffman block cannot be empty without the byte
/// that sizes its tree, and one that starts after a 32-bit size needs it there.
#[test]
fn a_zero_size_in_the_header() {
    let empty = |scheme: u8, lens: &[usize]| {
        for len in 4..=9 {
            let mut data = vec![scheme, 0, 0, 0];
            data.resize(len, 0);
            assert_eq!(
                decompress(&data).is_ok(),
                lens.contains(&len),
                "{scheme:#x}, {len} bytes"
            );
            if let Ok(out) = decompress(&data) {
                assert!(out.is_empty());
            }
        }
    };
    empty(0x10, &[4, 5, 6, 7, 8, 9]);
    empty(0x30, &[4, 5, 6, 7, 8, 9]);
    empty(0x11, &[8, 9]);
    empty(0x24, &[6, 7]);
    empty(0x28, &[6, 7]);
}

#[test]
fn unknown_and_empty_input_is_an_error() {
    assert!(decompress(&[]).is_err());
    assert!(decompress(&[0x10, 0, 0]).is_err());
    for first in 0..=255u8 {
        if ![0x10, 0x11, 0x24, 0x28, 0x30].contains(&first) {
            assert!(
                decompress(&[first, 1, 0, 0, 0, 0, 0, 0]).is_err(),
                "{first:#x}"
            );
        }
    }
    // Backwards LZ has its header at the end and cannot be recognised.
    assert!(decompress(include_bytes!("../../../../testdata/plain.blz")).is_err());
}

#[test]
fn limits_are_enforced() {
    for (_, name, packed, plain) in files() {
        let mut out = Vec::new();
        assert!(
            decompress_into(packed, &mut out, plain.len() - 1).is_err(),
            "{name}"
        );
        assert!(out.is_empty(), "{name}");
        assert!(
            decompress_into(packed, &mut out, plain.len()).is_ok(),
            "{name}"
        );
    }
}

/// The crate for the scheme a first byte names, if it names one.
fn crate_for(first: u8) -> Option<Decode> {
    Some(match first {
        0x10 => cartnip_lz10::decompress_into,
        0x11 => cartnip_lz11::decompress_into,
        0x24 | 0x28 => cartnip_huffman::decompress_into,
        0x30 => cartnip_rle::decompress_into,
        _ => return None,
    })
}

/// Same answer as the crate for the scheme the data names, which damage may have changed: the same
/// error or the same output and sizes.
fn same(data: &[u8], out: &mut Vec<u8>, other: &mut Vec<u8>) {
    const LIMIT: usize = 1 << 20;
    let Some(single) = crate_for(data[0]) else {
        assert!(decompress_into(data, out, LIMIT).is_err());
        return;
    };
    let (a, b) = (
        decompress_into(data, out, LIMIT),
        single(data, other, LIMIT),
    );
    // The same error, or the same info, and then the same bytes.
    assert_eq!(a, b);
    if let Ok(a) = a {
        assert!(out == other);
        assert_eq!(measure(data), Ok(a));
    }
    assert!(out.len() <= LIMIT && out.capacity() <= 2 * LIMIT);
}

#[test]
fn cut_and_damaged_files_give_what_the_single_crates_give() {
    let (mut out, mut other) = (Vec::new(), Vec::new());
    for (_, name, packed, _) in files() {
        let block = measure(packed).unwrap().compressed_size;
        for end in 0..block {
            if block > 512 && end % 7 != 0 && end + 16 < block {
                continue;
            }
            assert!(
                decompress_into(&packed[..end], &mut out, usize::MAX).is_err(),
                "{name}: accepted a cut at {end}"
            );
        }
        let mut data = packed.to_vec();
        for at in 0..data.len() {
            // Large files are sampled: every third byte, in one of the four ways. The crates for the
            // schemes damage every byte of the same files, except that `cartnip-rle` samples its two files over 2 KiB.
            let all = [0, 0xFF, data[at] ^ 0x80, data[at] ^ 1];
            let ways = match (packed.len() > 512, at % 3) {
                (false, _) => &all[..],
                (true, 0) => &all[at / 3 % 4..][..1],
                (true, _) => &[][..],
            };
            for &value in ways {
                let original = std::mem::replace(&mut data[at], value);
                same(&data, &mut out, &mut other);
                data[at] = original;
            }
        }
    }
}

#[test]
fn a_huge_claim_over_a_tiny_file_costs_nothing() {
    for first in [0x10, 0x11, 0x24, 0x28, 0x30] {
        let small = [first, 0xFF, 0xFF, 0xFF, 0x80, 0, 0, 0];
        let huge = [first, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0x80, 0, 0, 0];
        for data in [&small[..], &huge[..]] {
            let mut out = Vec::new();
            assert!(
                decompress_into(data, &mut out, usize::MAX).is_err(),
                "{first:#x}"
            );
            assert!(out.capacity() <= 2 << 20);
            assert!(measure(data).is_err());
        }
    }
}
