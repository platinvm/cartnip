//! Random textures of every format, 16x32 pixels, decoded by two independent implementations
//! (see `tools/make_fixtures.py`): `*.3dskit` is what 3DSkit wrote (RGBA bytes), `*.pk3ds` what
//! pk3DS's BCLIM code wrote (rows of RGBA in hex). Not every format has both: 3DSkit is wrong for
//! RGBA8 and A4, pk3DS has no ETC1 and fails on RGB8. Where they round or scale differently from
//! this crate, the comparison says how. Not tried on real textures by this test.

use cartnip_pica200::{decode, TextureFormat, TextureFormat::*};

const W: usize = 16;
const H: usize = 32;

struct Case {
    name: &'static str,
    format: TextureFormat,
    data: &'static [u8],
    dskit: Option<&'static [u8]>,
    pk3ds: Option<&'static str>,
}

macro_rules! file {
    ($name:literal, $ext:literal) => {
        concat!("../../../../testdata/pica200_", $name, ".", $ext)
    };
}

/// A format and the references that have it: `both`, `dskit` (3DSkit) or `pk3ds`.
macro_rules! case {
    ($name:literal, $format:expr, both) => {
        Case {
            dskit: Some(include_bytes!(file!($name, "3dskit"))),
            pk3ds: Some(include_str!(file!($name, "pk3ds"))),
            ..case!($name, $format, none)
        }
    };
    ($name:literal, $format:expr, dskit) => {
        Case {
            dskit: Some(include_bytes!(file!($name, "3dskit"))),
            ..case!($name, $format, none)
        }
    };
    ($name:literal, $format:expr, pk3ds) => {
        Case {
            pk3ds: Some(include_str!(file!($name, "pk3ds"))),
            ..case!($name, $format, none)
        }
    };
    ($name:literal, $format:expr, none) => {
        Case {
            name: $name,
            format: $format,
            data: include_bytes!(file!($name, "bin")),
            dskit: None,
            pk3ds: None,
        }
    };
}

fn cases() -> Vec<Case> {
    vec![
        case!("rgba8", Rgba8, pk3ds),
        case!("rgb8", Rgb8, dskit),
        case!("rgba5551", Rgba5551, both),
        case!("rgb565", Rgb565, both),
        case!("rgba4", Rgba4, both),
        case!("la8", La8, both),
        case!("hilo8", Hilo8, both),
        case!("l8", L8, both),
        case!("a8", A8, both),
        case!("la4", La4, both),
        case!("l4", L4, both),
        case!("a4", A4, pk3ds),
        case!("etc1", Etc1, dskit),
        case!("etc1a4", Etc1A4, dskit),
    ]
}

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
fn every_format_has_a_reference() {
    let cases = cases();
    assert_eq!(cases.len(), 14);
    for case in &cases {
        assert!(
            case.dskit.is_some() || case.pk3ds.is_some(),
            "{}",
            case.name
        );
        assert_eq!(
            case.data.len(),
            case.format.size_of(W, H).unwrap(),
            "{}",
            case.name
        );
        assert_eq!(
            TextureFormat::from_gpu(case.format as u32),
            Some(case.format)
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
        let ours = decode(case.data, W, H, case.format).unwrap();
        assert_eq!(ours.len(), expected.len(), "{}", case.name);
        let floats = matches!(case.format, Rgba5551 | Rgb565);
        for (i, (a, b)) in ours.iter().zip(expected).enumerate() {
            let (x, y, channel) = (i / 4 % W, i / 4 / W, i % 4);
            let tolerance = u8::from(floats && channel < 3);
            assert!(
                a >= b && a - b <= tolerance,
                "{} at ({x}, {y}) channel {channel}: {a} against {b}",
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
        let ours = decode(case.data, W, H, case.format).unwrap();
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

#[test]
fn every_length_cut_is_an_error() {
    for case in cases() {
        for end in 0..case.data.len() {
            assert!(
                decode(&case.data[..end], W, H, case.format).is_err(),
                "{} {end}",
                case.name
            );
        }
        // Extra bytes are ignored.
        let mut longer = case.data.to_vec();
        longer.extend([0xAA; 9]);
        assert!(
            decode(&longer, W, H, case.format).unwrap()
                == decode(case.data, W, H, case.format).unwrap()
        );
    }
}

/// Every byte of every texture set to several values: always decodes, to the right size, and
/// changes only the pixels that byte belongs to (at most 2 for the 4-bit formats, 16 for ETC1).
#[test]
fn every_damaged_byte_decodes() {
    for case in cases() {
        let base = decode(case.data, W, H, case.format).unwrap();
        let mut data = case.data.to_vec();
        for at in 0..data.len() {
            for value in [
                0,
                0xFF,
                data[at] ^ 0x80,
                data[at] ^ 1,
                data[at] ^ 0x0F,
                data[at] ^ 0xF0,
            ] {
                let original = std::mem::replace(&mut data[at], value);
                let image = decode(&data, W, H, case.format).unwrap();
                assert_eq!(image.len(), W * H * 4);
                let changed = image
                    .chunks(4)
                    .zip(base.chunks(4))
                    .filter(|(a, b)| a != b)
                    .count();
                let most = match case.format {
                    Etc1 | Etc1A4 => 16,
                    L4 | A4 => 2,
                    _ => 1,
                };
                assert!(changed <= most, "{} byte {at}: {changed} pixels", case.name);
                data[at] = original;
            }
        }
    }
}

#[test]
fn huge_sizes_allocate_nothing() {
    for case in cases() {
        for (w, h) in [
            (1 << 20, 1 << 20),
            (usize::MAX & !7, 8),
            (8, usize::MAX & !7),
            (1 << 31, 1 << 31),
        ] {
            assert!(decode(case.data, w, h, case.format).is_err());
        }
        // 0 pixels is fine.
        assert!(decode(&[], 0, 1 << 40, case.format).unwrap().is_empty());
        assert!(decode(&[], 1 << 40, 0, case.format).unwrap().is_empty());
    }
}
