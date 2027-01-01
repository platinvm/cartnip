//! The header vectors are the first bytes that ndspy 4.2.0 (`lz10.compress`) and nlzss11 1.10
//! (`compress`) gave for inputs of 1, 0xFF_FFFF, 0x100_0000 and 0x100_0001 zero bytes. ndspy cannot
//! write outputs of 16 MiB and more, nlzss11 writes them with the extended size. They were copied
//! by hand from a run of the tools; `tools/make_fixtures.py` in the `lz10` and `lz11` pull requests
//! repeats the calls and asserts the same bytes. Everything else is compared with a plain loop.
//!
//! Not tried on real game files.

use cartnip_core::Error;
use cartnip_cx_common::{decode_lz, header, Scheme, Sink, TRUNCATED};

#[test]
fn headers_written_by_ndspy_and_nlzss11() {
    let cases: &[(&[u8], Scheme, usize, usize)] = &[
        (&[0x10, 0x01, 0x00, 0x00, 0x00, 0x00], Scheme::Lz10, 1, 4),
        (
            &[0x10, 0xFF, 0xFF, 0xFF, 0x1F, 0x00],
            Scheme::Lz10,
            0xFF_FFFF,
            4,
        ),
        (
            &[0x11, 0xFF, 0xFF, 0xFF, 0x3F, 0x00],
            Scheme::Lz11,
            0xFF_FFFF,
            4,
        ),
        (
            &[0x11, 0, 0, 0, 0, 0, 0, 1, 0x3F],
            Scheme::Lz11,
            0x100_0000,
            8,
        ),
        (
            &[0x11, 0, 0, 0, 1, 0, 0, 1, 0x3F],
            Scheme::Lz11,
            0x100_0001,
            8,
        ),
    ];
    for &(data, scheme, size, start) in cases {
        assert_eq!(header(data), Ok((scheme, size, start)));
    }
}

#[test]
fn every_type_byte_and_short_input() {
    for byte in 0..=255u8 {
        let known = [0x10, 0x11, 0x24, 0x28, 0x30].contains(&byte);
        assert_eq!(header(&[byte, 4, 0, 0]).is_ok(), known, "type {byte:#x}");
    }
    let data = [0x30, 5, 0, 0, 9, 9, 9, 9];
    for end in 0..4 {
        assert!(header(&data[..end]).is_err());
    }
    assert_eq!(header(&data[..4]), Ok((Scheme::Rle, 5, 4)));
    // A zero size with no room for an extended one is an empty output, except for LZ11: nlzss11
    // 1.10 refuses b"\x11\0\0\0" and the same with one or two more bytes, and ndspy 4.2.0
    // reads b"\x10\0\0\0" as empty.
    assert_eq!(header(&[0x24, 0, 0, 0]), Ok((Scheme::Huffman4, 0, 4)));
    assert_eq!(header(&[0x10, 0, 0, 0, 1, 2, 3]), Ok((Scheme::Lz10, 0, 4)));
    for end in 4..8 {
        assert!(header(&[0x11, 0, 0, 0, 0, 0, 0, 0][..end]).is_err());
    }
    assert_eq!(
        header(&[0x11, 0, 0, 0, 0, 0, 0, 0]),
        Ok((Scheme::Lz11, 0, 8))
    );
    assert_eq!(
        header(&[0x28, 0, 0, 0, 7, 0, 0, 0]),
        Ok((Scheme::Huffman8, 7, 8))
    );
}

/// What a decoder asks of a sink, written as the simplest possible loop.
fn naive(ops: &[(usize, usize)]) -> Vec<u8> {
    let mut out = Vec::new();
    for &(back, n) in ops {
        if back == 0 {
            for i in 0..n {
                out.push(i as u8 ^ 0x5A);
            }
        } else {
            for _ in 0..n {
                out.push(out[out.len() - back]);
            }
        }
    }
    out
}

#[test]
fn vec_sink_repeats_like_a_byte_loop() {
    // (0, n) writes n literals; (back, n) repeats, including overlapping and n > back.
    let ops = [
        (0, 7),
        (1, 1),
        (1, 40),
        (3, 2),
        (3, 100),
        (7, 7),
        (50, 1),
        (47, 300),
    ];
    let mut out = Vec::new();
    for &(back, n) in &ops {
        if back == 0 {
            for i in 0..n {
                Sink::push(&mut out, i as u8 ^ 0x5A);
            }
        } else {
            Sink::repeat(&mut out, back, n);
        }
    }
    assert_eq!(out, naive(&ops));
    Sink::fill(&mut out, 9, 3);
    assert!(out.ends_with(&[9, 9, 9]));
}

#[test]
fn lz_loop_guards() {
    let one = |_: &[u8], _: usize| Ok((3, 1, 1));
    let mut out = Vec::new();
    // Flags say "match" first, but nothing is there to repeat.
    assert!(decode_lz(&[0x80, 0], 0, 4, &mut out, one).is_err());
    // The last match may run over the declared size and is cut there.
    let mut out = Vec::new();
    let end = decode_lz(&[0x40, b'a', 0], 0, 3, &mut out, one).unwrap();
    assert_eq!((out.as_slice(), end), (&b"aaa"[..], 3));
    // Missing input is an error, not a panic.
    assert_eq!(decode_lz(&[], 0, 1, &mut Vec::new(), one), Err(TRUNCATED));
    assert!(matches!(TRUNCATED, Error::Invalid(_)));
}
