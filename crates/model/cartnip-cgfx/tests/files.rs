//! CGFX files written by SPICA (gdkchan, Unlicense), one texture of each format, and its own
//! reading of them, in `*.spica`: the names in every dictionary (of the objects and of the
//! dictionary's own tree) and each texture's size, format, mip levels and a hash of its pixels,
//! which are turned top row first and reduced to the bits the format has, as 5 bits are widened to
//! 8 differently by SPICA and by this crate. Not tried on real files by this test.

use cartnip_cgfx::{Cgfx, CgfxExt, Kind, TextureFormat, TextureFormat::*, TextureKind};
use cartnip_core::{Confidence, Error, Probe};
use std::fmt::Write;

macro_rules! fixture {
    ($($name:literal),* $(,)?) => {
        [$(($name,
            include_bytes!(concat!("../../../../testdata/cgfx_", $name, ".cgfx")) as &[u8],
            include_str!(concat!("../../../../testdata/cgfx_", $name, ".spica")))),*]
    };
}

const FILES: [(&str, &[u8], &str); 20] = fixture![
    "rgba8_16x8",
    "rgb8_16x8",
    "rgba5551_16x8",
    "rgb565_16x8",
    "rgba4_16x8",
    "la8_16x8",
    "hilo8_16x8",
    "l8_16x8",
    "a8_16x8",
    "la4_16x8",
    "l4_16x8",
    "a4_16x8",
    "etc1_16x8",
    "etc1a4_16x8",
    "rgba8_32x24",
    "etc1_32x24",
    "la4_32x24",
    "many",
    "mips",
    "empty",
];

const NAMES: [&str; 16] = [
    "models",
    "textures",
    "luts",
    "materials",
    "shaders",
    "cameras",
    "lights",
    "fogs",
    "scenes",
    "skeletal",
    "material-anim",
    "visibility",
    "camera-anim",
    "light-anim",
    "fog-anim",
    "emitters",
];

fn hash(rgba: &[u8], format: TextureFormat) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for p in rgba.chunks_exact(4) {
        let [mut r, mut g, mut b, mut a] = [p[0], p[1], p[2], p[3]];
        match format {
            Rgba5551 => (r, g, b, a) = (r >> 3, g >> 3, b >> 3, a >> 7),
            Rgb565 => (r, g, b) = (r >> 3, g >> 2, b >> 3),
            Rgba4 | La4 => (r, g, b, a) = (r >> 4, g >> 4, b >> 4, a >> 4),
            L4 => (r, g, b) = (r >> 4, g >> 4, b >> 4),
            A4 => a >>= 4,
            _ => {}
        }
        for v in [r, g, b, a] {
            h = (h ^ u64::from(v)).wrapping_mul(0x100000001b3);
        }
    }
    format!("{h:016x}")
}

/// What `SpicaRef dump` prints for a file, from this crate.
fn dump(file: &[u8]) -> String {
    let cgfx = file.as_cgfx().unwrap();
    let mut out = String::new();
    for (kind, name) in Kind::ALL.into_iter().zip(NAMES) {
        let dictionary = cgfx.dictionary(kind).unwrap();
        let objects = dictionary.object_names().unwrap();
        writeln!(out, " dict {name} {} {}", objects.len(), objects.join(",")).unwrap();
        let keys = dictionary.names().unwrap();
        writeln!(out, " keys {name} {} {}", keys.len(), keys.join(",")).unwrap();
    }
    for texture in cgfx.textures().unwrap() {
        let texture = texture.unwrap();
        let (w, h) = (texture.width(), texture.height());
        let pixels = hash(&texture.to_rgba8(0).unwrap(), texture.format());
        let format = texture.format() as u32;
        let (name, mips) = (texture.name().unwrap(), texture.mip_levels());
        writeln!(out, " tex {name} {w}x{h} fmt {format} mips {mips} {pixels}").unwrap();
    }
    out
}

#[test]
fn what_spica_reads_is_what_we_read() {
    for (name, file, spica) in FILES {
        assert_eq!(dump(file), spica, "{name}");
    }
}

#[test]
fn every_format_is_there() {
    let mut seen = std::collections::HashSet::new();
    for (name, file, _) in FILES {
        for texture in file.as_cgfx().unwrap().textures().unwrap() {
            let texture = texture.unwrap();
            assert_eq!(texture.kind(), TextureKind::Image);
            assert_eq!(texture.faces(), 1);
            let (w, h) = (texture.width() as usize, texture.height() as usize);
            // SPICA pads each buffer to a multiple of 0x80 bytes, and the file with mip levels has
            // the 8x8 level as well.
            let first = texture.format().size_of(w, h).unwrap();
            let expected = if name == "mips" {
                first + 8 * 8 * 2
            } else {
                first.next_multiple_of(0x80)
            };
            let data = texture.data(0).unwrap();
            assert_eq!(
                cartnip_core::Source::size(&data) as usize,
                expected,
                "{name}"
            );
            seen.insert(texture.format());
        }
    }
    assert_eq!(seen.len(), 14);
}

#[test]
fn the_header_is_read() {
    for (name, file, _) in FILES {
        let cgfx = file.as_cgfx().unwrap();
        assert_eq!(cgfx.revision(), 0x0500_0000, "{name}");
        assert_eq!(<Cgfx<&[u8]>>::probe(&file), Confidence::Certain);
    }
    let many = FILES[17].1.as_cgfx().unwrap();
    assert_eq!(many.dictionary(Kind::Textures).unwrap().len(), 14);
    assert!(many.dictionary(Kind::Models).unwrap().is_empty());
    let found = many
        .dictionary(Kind::Textures)
        .unwrap()
        .find("l8_16x8")
        .unwrap()
        .unwrap();
    assert_eq!(found.object_type().unwrap(), 0x2000_0011);
    assert!(many
        .dictionary(Kind::Textures)
        .unwrap()
        .find("nothing")
        .unwrap()
        .is_none());
    assert!(many.dictionary(Kind::Textures).unwrap().entry(14).is_err());
}

#[test]
fn mip_levels_are_counted_and_the_first_is_decoded() {
    let mips = FILES[18].1.as_cgfx().unwrap();
    let texture = mips.textures().unwrap().next().unwrap().unwrap();
    assert_eq!(texture.mip_levels(), 2);
    assert_eq!(texture.to_rgba8(0).unwrap().len(), 16 * 16 * 4);
}

#[test]
fn bytes_after_the_declared_size_are_ignored() {
    let (_, file, spica) = FILES[17];
    let mut longer = file.to_vec();
    longer.extend([0xEE; 100]);
    assert_eq!(dump(&longer), spica);
}

#[test]
fn what_is_not_a_cgfx_is_refused() {
    let good = FILES[0].1.to_vec();
    assert!(good.as_cgfx().is_ok());
    let changed = |at: usize, value: &[u8]| {
        let mut bad = good.clone();
        bad[at..at + value.len()].copy_from_slice(value);
        bad
    };
    assert!(matches!(
        changed(0, b"CGFY").as_cgfx(),
        Err(Error::BadMagic { .. })
    ));
    assert_eq!(
        <Cgfx<&[u8]>>::probe(&changed(0, b"CGFY").as_slice()),
        Confidence::No
    );
    assert!(matches!(
        changed(4, &[0xFE, 0xFF]).as_cgfx(),
        Err(Error::Unsupported(_))
    ));
    assert!(matches!(
        changed(4, &[0, 0]).as_cgfx(),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        changed(6, &[0x10, 0]).as_cgfx(),
        Err(Error::Invalid(_))
    ));
    for revision in [0u32, 0x0100_0000, 0x0600_0000, 0xFF00_0000] {
        let bad = changed(8, &revision.to_le_bytes());
        assert!(
            matches!(bad.as_cgfx(), Err(Error::Unsupported(_))),
            "{revision:x}"
        );
        assert_eq!(<Cgfx<&[u8]>>::probe(&bad.as_slice()), Confidence::Likely);
    }
    // More than the file, or less than the header.
    assert!(changed(0xC, &(good.len() as u32 + 1).to_le_bytes())
        .as_cgfx()
        .is_err());
    assert!(changed(0xC, &0x1Cu32.to_le_bytes()).as_cgfx().is_err());
    assert!(changed(0x10, &[0; 4]).as_cgfx().is_err());
    assert!(changed(0x14, b"DATX").as_cgfx().is_err());
    assert!(changed(0x18, &[4, 0, 0, 0]).as_cgfx().is_err());
}

#[test]
fn a_texture_with_something_wrong_is_an_error() {
    let file = FILES[0].1;
    let cgfx = file.as_cgfx().unwrap();
    let entry = cgfx.dictionary(Kind::Textures).unwrap().entry(0).unwrap();
    // Where the object is: read back from the file, as it is after the DICT.
    let object = file.windows(4).position(|w| w == b"TXOB").unwrap() - 4;
    assert_eq!(entry.object_type().unwrap(), 0x2000_0011);
    let changed = |at: usize, value: &[u8]| {
        let mut bad = file.to_vec();
        bad[object + at..object + at + value.len()].copy_from_slice(value);
        bad
    };
    let first = |bad: &[u8]| {
        bad.as_cgfx()
            .unwrap()
            .textures()
            .unwrap()
            .next()
            .unwrap()
            .err()
    };
    assert!(first(&changed(0, &[1, 2, 3, 4])).is_some());
    assert!(first(&changed(4, b"TXOC")).is_some());
    assert!(first(&changed(0x34, &[14, 0, 0, 0])).is_some());
    assert!(first(&changed(0x18, &[0; 4])).is_some());
    assert!(first(&changed(0x1C, &[0; 4])).is_some());
    // The image disagrees with the texture about the size.
    let bad = changed(0x18, &[24, 0, 0, 0]);
    let texture = bad
        .as_cgfx()
        .unwrap()
        .textures()
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert!(texture.data(0).is_err());
    assert!(texture.to_rgba8(0).is_err());
    assert!(texture.data(1).is_err());
    // The image pointer points outside the file.
    let bad = changed(0x38, &[0xF0, 0xFF, 0xFF, 0x7F]);
    let texture = bad
        .as_cgfx()
        .unwrap()
        .textures()
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert!(texture.data(0).is_err());
}
