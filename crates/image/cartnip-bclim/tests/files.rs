//! BCLIM files written by our own script (`tools/make_fixtures.py`), one of each format at two
//! sizes that are not powers of two, with random pixels. Two independent implementations read
//! them: `*.3dskit` is what 3DSkit wrote (RGBA bytes, cropped), `*.pk3ds` what pk3DS's BCLIM class
//! wrote (rows of RGBA in hex). Not every format has both: 3DSkit is wrong for RGBA8 and A4, pk3DS
//! has no ETC1 and fails on RGB8. Where they round or scale differently from this crate, the
//! comparison says how. The palette variant is compared with pk3DS through its palette, as
//! pk3DS reads the colours as RGB565. Not tried on real files by this test.

use cartnip_bclim::{BclimExt, TextureFormat, TextureFormat::*};
use cartnip_core::{Confidence, Error, Probe};

struct Case {
    name: &'static str,
    file: &'static [u8],
    format: TextureFormat,
    size: (usize, usize),
    dskit: Option<&'static [u8]>,
    pk3ds: Option<&'static str>,
}

macro_rules! file {
    ($name:literal, $size:literal, $ext:literal) => {
        concat!("../../../../testdata/bclim_", $name, "_", $size, ".", $ext)
    };
}

/// A format at a size, and the references that have it: `both`, `dskit` (3DSkit) or `pk3ds`.
macro_rules! case {
    ($name:literal, $size:literal, $format:expr, both) => {
        Case {
            dskit: Some(include_bytes!(file!($name, $size, "3dskit"))),
            pk3ds: Some(include_str!(file!($name, $size, "pk3ds"))),
            ..case!($name, $size, $format, none)
        }
    };
    ($name:literal, $size:literal, $format:expr, dskit) => {
        Case {
            dskit: Some(include_bytes!(file!($name, $size, "3dskit"))),
            ..case!($name, $size, $format, none)
        }
    };
    ($name:literal, $size:literal, $format:expr, pk3ds) => {
        Case {
            pk3ds: Some(include_str!(file!($name, $size, "pk3ds"))),
            ..case!($name, $size, $format, none)
        }
    };
    ($name:literal, $size:literal, $format:expr, none) => {
        Case {
            name: concat!($name, "_", $size),
            file: include_bytes!(file!($name, $size, "bclim")),
            format: $format,
            size: match $size {
                "20x12" => (20, 12),
                _ => (12, 20),
            },
            dskit: None,
            pk3ds: None,
        }
    };
}

macro_rules! both_sizes {
    ($name:literal, $format:expr, $refs:ident) => {
        [
            case!($name, "20x12", $format, $refs),
            case!($name, "12x20", $format, $refs),
        ]
    };
}

fn cases() -> Vec<Case> {
    [
        both_sizes!("l8", L8, both),
        both_sizes!("a8", A8, both),
        both_sizes!("la4", La4, both),
        both_sizes!("la8", La8, both),
        both_sizes!("hilo8", Hilo8, both),
        both_sizes!("rgb565", Rgb565, both),
        both_sizes!("rgb8", Rgb8, dskit),
        both_sizes!("rgba5551", Rgba5551, both),
        both_sizes!("rgba4", Rgba4, both),
        both_sizes!("rgba8", Rgba8, pk3ds),
        both_sizes!("etc1", Etc1, dskit),
        both_sizes!("etc1a4", Etc1A4, dskit),
        both_sizes!("l4", L4, both),
        both_sizes!("a4", A4, pk3ds),
    ]
    .into_iter()
    .flatten()
    .collect()
}

const PALETTES: [(&str, &[u8], Option<&str>, u16); 5] = [
    (
        "palette3",
        include_bytes!("../../../../testdata/bclim_palette3.bclim"),
        Some(include_str!("../../../../testdata/bclim_palette3.pk3ds")),
        3,
    ),
    (
        "palette15",
        include_bytes!("../../../../testdata/bclim_palette15.bclim"),
        Some(include_str!("../../../../testdata/bclim_palette15.pk3ds")),
        15,
    ),
    // pk3DS reads sixteen colours as 8 bits per index, and fails.
    (
        "palette16",
        include_bytes!("../../../../testdata/bclim_palette16.bclim"),
        None,
        16,
    ),
    (
        "palette17",
        include_bytes!("../../../../testdata/bclim_palette17.bclim"),
        Some(include_str!("../../../../testdata/bclim_palette17.pk3ds")),
        17,
    ),
    (
        "palette40",
        include_bytes!("../../../../testdata/bclim_palette40.bclim"),
        Some(include_str!("../../../../testdata/bclim_palette40.pk3ds")),
        40,
    ),
];

fn parse_rows(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for (y, line) in text.lines().enumerate() {
        let (label, hex) = line.rsplit_once(' ').unwrap();
        assert_eq!(label, format!("row {y}"));
        out.extend(
            (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()),
        );
    }
    out
}

#[test]
fn headers_are_read() {
    let cases = cases();
    assert_eq!(cases.len(), 28);
    for case in &cases {
        let image = case.file.as_bclim().unwrap();
        assert_eq!(image.format(), case.format, "{}", case.name);
        assert_eq!(
            (image.width().into(), image.height().into()),
            case.size,
            "{}",
            case.name
        );
        assert_eq!(image.orientation(), 0);
        assert_eq!(image.palette_len(), None);
        let (w, h) = image.stored_size();
        assert_eq!(
            (w, h),
            (
                case.size.0.next_power_of_two().max(8),
                case.size.1.next_power_of_two().max(8)
            )
        );
        assert_eq!(
            image.data().len(),
            case.format.size_of(w, h).unwrap(),
            "{}",
            case.name
        );
        assert!(case.dskit.is_some() || case.pk3ds.is_some());
        assert_eq!(
            <cartnip_bclim::Bclim<&[u8]>>::probe(&case.file),
            Confidence::Certain
        );
    }
}

/// 3DSkit scales 5 and 6 bits to 8 with a float (`v * 8.2258`, `v * 4.0476`) and truncates: up to 1
/// lower than repeating the top bits, in the red, green and blue of RGBA5551 and RGB565. Alpha and
/// everything else is the same byte for byte.
#[test]
fn matches_3dskit() {
    for case in cases() {
        let Some(expected) = case.dskit else { continue };
        let ours = case.file.as_bclim().unwrap().to_rgba8().unwrap();
        assert_eq!(ours.len(), case.size.0 * case.size.1 * 4);
        assert_eq!(ours.len(), expected.len(), "{}", case.name);
        let floats = matches!(case.format, Rgba5551 | Rgb565);
        for (i, (a, b)) in ours.iter().zip(expected).enumerate() {
            let tolerance = u8::from(floats && i % 4 < 3);
            assert!(
                a >= b && a - b <= tolerance,
                "{} byte {i}: {a} against {b}",
                case.name
            );
        }
    }
}

/// pk3DS keeps 4-bit values as they are (0 to 15), gives HILO8 a blue of 255, makes 6-bit green 4
/// times its value, and scales 5 bits to 8 with a table that is `v * 255 / 31` rounded down (up to
/// 1 lower than repeating the top bits, `v << 3 | v >> 2`, which is what Citra and this crate do).
/// That slack is allowed in the red and blue of RGB565 and the red, green and blue of RGBA5551
/// only: the 6-bit green and the alpha are mapped exactly. The pixels are converted to pk3DS's
/// values before they are compared.
#[test]
fn matches_pk3ds() {
    for case in cases() {
        let Some(text) = case.pk3ds else { continue };
        let expected = parse_rows(text);
        let ours = case.file.as_bclim().unwrap().to_rgba8().unwrap();
        assert_eq!(ours.len(), expected.len(), "{}", case.name);
        for (i, (p, q)) in ours.chunks(4).zip(expected.chunks(4)).enumerate() {
            let [r, g, b, a] = [p[0], p[1], p[2], p[3]];
            let mapped = match case.format {
                L4 => [r / 17, g / 17, b / 17, a],
                A4 => [r, g, b, a / 17],
                La4 => [r / 17, g / 17, b / 17, a / 17],
                Hilo8 => [r, g, 255, a],
                Rgb565 => [r, g >> 2 << 2, b, a],
                _ => [r, g, b, a],
            };
            let slack = |channel: usize| match case.format {
                Rgba5551 => channel < 3,
                Rgb565 => channel == 0 || channel == 2,
                _ => false,
            };
            assert!(
                mapped
                    .iter()
                    .zip(q)
                    .enumerate()
                    .all(|(c, (a, b))| a >= b && a - b <= u8::from(slack(c))),
                "{} pixel {i}: {mapped:?} against {q:?}",
                case.name
            );
        }
    }
}

/// pk3DS reads the palette as RGB565, we read RGBA5551. Every pixel pk3DS shows is one of the
/// palette's colours as RGB565, and ours must be one of the RGBA5551 colours of the palette
/// entries that give it, so the indices are compared, not the colours.
#[test]
fn palette_images_match_pk3ds_through_the_palette() {
    let rgb565 = |v: u16| {
        let five = |c: u16| (u32::from(c) * 255 / 31) as u8;
        [five(v >> 11), (v >> 5 & 63) as u8 * 4, five(v & 31), 255]
    };
    let rgba5551 = |v: u16| {
        let five = |c: u16| ((c & 31) << 3 | (c & 31) >> 2) as u8;
        [
            five(v >> 11),
            five(v >> 6),
            five(v >> 1),
            (v & 1) as u8 * 255,
        ]
    };
    for (name, file, pk3ds, count) in PALETTES {
        let image = file.as_bclim().unwrap();
        assert_eq!(image.palette_len(), Some(count), "{name}");
        assert_eq!(
            (image.width(), image.height(), image.format()),
            (40, 30, Rgba5551)
        );
        let ours = image.to_rgba8().unwrap();
        assert_eq!(ours.len(), 40 * 30 * 4);
        let data: &[u8] = image.data();
        let colors: Vec<u16> = (0..count as usize)
            .map(|i| u16::from_le_bytes([data[4 + i * 2], data[5 + i * 2]]))
            .collect();
        // Whatever a reader sees, it is one of the colours.
        assert!(
            ours.chunks(4)
                .all(|p| colors.iter().any(|&c| rgba5551(c) == p)),
            "{name}"
        );
        let Some(text) = pk3ds else { continue };
        let expected = parse_rows(text);
        assert_eq!(expected.len(), ours.len());
        let mut seen = std::collections::HashSet::new();
        for (p, q) in ours.chunks(4).zip(expected.chunks(4)) {
            let options: Vec<[u8; 4]> = colors
                .iter()
                .filter(|&&c| rgb565(c) == q)
                .map(|&c| rgba5551(c))
                .collect();
            assert!(
                options.iter().any(|o| o == p),
                "{name}: {p:?} against {q:?}"
            );
            seen.insert(q.to_vec());
        }
        // Not one colour only, or this would show nothing.
        assert!(seen.len() >= count.min(8) as usize, "{name}");
    }
}

#[test]
fn the_pixels_are_the_bytes_before_the_footer() {
    for case in cases().iter().step_by(5) {
        let expected = case.file.as_bclim().unwrap().to_rgba8().unwrap();
        // Something in front, such as the names and earlier images of a pack.
        for junk in [1, 7, 100] {
            let mut file = vec![0xEE; junk];
            file.extend(case.file);
            let image = file.as_bclim().unwrap();
            assert!(image.to_rgba8().unwrap() == expected, "{}", case.name);
            assert_eq!(image.data().len(), case.file.len() - 0x28);
        }
    }
}

#[test]
fn unknown_formats_and_orientations_are_errors() {
    let case = &cases()[0];
    let mut file = case.file.to_vec();
    let at = file.len() - 0x28;
    for format in 14..=255 {
        file[at + 0x20] = format;
        assert!(matches!(file.as_bclim(), Err(Error::Unsupported(_))));
        assert_eq!(
            <cartnip_bclim::Bclim<&[u8]>>::probe(&file.as_slice()),
            Confidence::Likely
        );
    }
    file[at + 0x20] = 0;
    for orientation in 1..=255 {
        file[at + 0x21] = orientation;
        let image = file.as_bclim().unwrap();
        assert_eq!(image.orientation(), orientation);
        assert!(matches!(image.to_rgba8(), Err(Error::Unsupported(_))));
    }
}

/// Errors are fine; panics are not, and neither is output out of proportion to the file.
fn check(file: &[u8]) {
    let Ok(image) = file.as_bclim() else { return };
    let Ok(rgba) = image.to_rgba8() else { return };
    assert_eq!(
        rgba.len(),
        usize::from(image.width()) * usize::from(image.height()) * 4
    );
    // 4 bits a pixel make 32, and the data is in the file.
    assert!(rgba.len() <= 8 * file.len());
}

#[test]
fn every_length_cut_is_an_error() {
    let palette = PALETTES.iter().map(|p| p.1);
    for file in cases().iter().map(|c| c.file).chain(palette) {
        // Without the end, the footer is gone.
        for end in 0..file.len() {
            assert!(file[..end].as_bclim().is_err());
        }
        // Without the start, the data is larger than the file.
        for start in 1..file.len() {
            assert!(file[start..].as_bclim().is_err());
        }
    }
}

#[test]
fn every_damaged_byte_is_handled() {
    let palette = PALETTES.iter().map(|p| p.1);
    let some = cases()
        .into_iter()
        .filter(|c| c.size == (20, 12))
        .map(|c| c.file);
    for file in some.chain(palette) {
        let mut data = file.to_vec();
        // The pixels: one byte in 7 is enough, they are all alike. The footer: every byte.
        let footer = data.len() - 0x28;
        for at in (0..data.len()).filter(|&at| at >= footer || at % 7 == 0) {
            for value in [
                0,
                0xFF,
                data[at] ^ 0x80,
                data[at] ^ 1,
                data[at] ^ 0x0F,
                data[at] ^ 0xF0,
            ] {
                let original = std::mem::replace(&mut data[at], value);
                check(&data);
                data[at] = original;
            }
        }
    }
}

#[test]
fn a_huge_size_in_the_footer_costs_nothing() {
    let case = &cases()[0];
    let mut file = case.file.to_vec();
    let at = file.len() - 0x28;
    for (w, h) in [(65535u16, 65535u16), (65535, 1), (1, 65535), (0, 5)] {
        file[at + 0x1C..at + 0x1E].copy_from_slice(&w.to_le_bytes());
        file[at + 0x1E..at + 0x20].copy_from_slice(&h.to_le_bytes());
        match file.as_bclim() {
            Ok(image) => assert!(image.to_rgba8().is_err()),
            Err(_) => assert_eq!(w, 0),
        }
    }
}
