//! BCH files written by SPICA (gdkchan, Unlicense), version 0x21, one texture of each format, and
//! its own reading of them, in `*.spica`: the names in every dictionary's tree and each texture's
//! size, format, mip levels and a hash of its pixels, which are turned top row first and reduced to
//! the bits the format has, as 5 bits are widened to 8 differently by SPICA and by this crate. The
//! object names of the dictionaries other than the textures are not compared: this crate does not
//! read the objects. Not tried on real files by this test, and not on version 7, which the real
//! files have.

use cartnip_bch::{Bch, BchExt, Kind, TextureFormat, TextureFormat::*, TextureKind};
use cartnip_core::{Confidence, Error, Probe, Source};
use std::fmt::Write;

macro_rules! fixture {
    ($($name:literal),* $(,)?) => {
        [$(($name,
            include_bytes!(concat!("../../../../testdata/bch_", $name, ".bch")) as &[u8],
            include_str!(concat!("../../../../testdata/bch_", $name, ".spica")))),*]
    };
}

const FILES: [(&str, &[u8], &str); 23] = fixture![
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
    "many_v7",
    "many_v8",
    "many_v20",
];

const NAMES: [&str; 15] = [
    "models",
    "materials",
    "shaders",
    "textures",
    "luts",
    "lights",
    "cameras",
    "fogs",
    "skeletal",
    "material-anim",
    "visibility",
    "light-anim",
    "camera-anim",
    "fog-anim",
    "scenes",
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
    let bch = file.as_bch().unwrap();
    let mut out = String::new();
    let (b, f, c, flags) = (
        bch.backward_compatibility(),
        bch.forward_compatibility(),
        bch.converter_version(),
        bch.flags(),
    );
    writeln!(out, " version {b} {f} converter {c} flags {flags}").unwrap();
    let textures: Vec<_> = bch.textures().unwrap().map(Result::unwrap).collect();
    for (kind, name) in Kind::ALL.into_iter().zip(NAMES) {
        let keys = bch.dictionary(kind).unwrap().names().unwrap();
        if kind == Kind::Textures {
            let names: Vec<_> = textures.iter().map(|t| t.name().unwrap()).collect();
            writeln!(out, " dict {name} {} {}", names.len(), names.join(",")).unwrap();
        }
        writeln!(out, " keys {name} {} {}", keys.len(), keys.join(",")).unwrap();
    }
    for texture in textures {
        let (w, h) = (texture.width(), texture.height());
        let pixels = hash(&texture.to_rgba8(0).unwrap(), texture.format());
        let (name, format, mips) = (
            texture.name().unwrap(),
            texture.format() as u32,
            texture.mip_levels(),
        );
        writeln!(out, " tex {name} {w}x{h} fmt {format} mips {mips} {pixels}").unwrap();
    }
    out
}

/// What SPICA printed, without the names of the objects of the dictionaries that are not read.
fn spica(text: &str) -> String {
    text.lines()
        .filter(|l| !l.starts_with(" dict ") || l.starts_with(" dict textures "))
        .map(|l| format!("{l}\n"))
        .collect()
}

#[test]
fn what_spica_reads_is_what_we_read() {
    for (name, file, text) in FILES {
        assert_eq!(dump(file), spica(text), "{name}");
    }
}

#[test]
fn every_format_is_there() {
    let mut seen = std::collections::HashSet::new();
    for (name, file, _) in FILES {
        for texture in file.as_bch().unwrap().textures().unwrap() {
            let texture = texture.unwrap();
            assert_eq!(texture.kind(), TextureKind::Image);
            assert_eq!(texture.faces(), 1);
            let (w, h) = (texture.width() as usize, texture.height() as usize);
            assert_eq!(
                texture.data(0).unwrap().size() as usize,
                texture.format().size_of(w, h).unwrap(),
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
        let bch = file.as_bch().unwrap();
        // The older versions have no second raw data section, and versions before 8 no flags.
        let (version, flags) = match name {
            "many_v7" => (7, 0),
            "many_v8" => (8, 1),
            "many_v20" => (0x20, 1),
            _ => (0x21, 1),
        };
        assert_eq!(
            (
                bch.backward_compatibility(),
                bch.forward_compatibility(),
                bch.converter_version()
            ),
            (version, version, 42607),
            "{name}"
        );
        assert_eq!(bch.flags(), flags, "{name}");
        assert_eq!(<Bch<&[u8]>>::probe(&file), Confidence::Certain);
    }
    let many = FILES[17].1.as_bch().unwrap();
    let textures = many.dictionary(Kind::Textures).unwrap();
    assert_eq!(textures.len(), 14);
    assert!(many.dictionary(Kind::Models).unwrap().is_empty());
    let found = textures.find("l8_16x8").unwrap().unwrap();
    assert!(found.object().is_ok());
    assert!(textures.find("nothing").unwrap().is_none());
    assert!(textures.entry(14).is_err());
}

#[test]
fn mip_levels_are_counted_and_the_first_is_decoded() {
    let texture = FILES[18]
        .1
        .as_bch()
        .unwrap()
        .textures()
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert_eq!(texture.mip_levels(), 2);
    assert_eq!(texture.to_rgba8(0).unwrap().len(), 16 * 16 * 4);
    assert!(texture.data(1).is_err());
}

#[test]
fn what_is_not_a_bch_is_refused() {
    let good = FILES[0].1.to_vec();
    let changed = |at: usize, value: &[u8]| {
        let mut bad = good.clone();
        bad[at..at + value.len()].copy_from_slice(value);
        bad
    };
    assert!(matches!(
        changed(0, b"BCX\0").as_bch(),
        Err(Error::BadMagic { .. })
    ));
    assert_eq!(
        <Bch<&[u8]>>::probe(&changed(0, b"BCX\0").as_slice()),
        Confidence::No
    );
    for version in [0u8, 6, 0x22, 0xFF] {
        let bad = changed(4, &[version, 0xFF]);
        assert!(
            matches!(bad.as_bch(), Err(Error::Unsupported(_))),
            "{version}"
        );
        assert_eq!(<Bch<&[u8]>>::probe(&bad.as_slice()), Confidence::Likely);
    }
    // Written for an older version than it needs.
    assert!(matches!(
        changed(5, &[0x20]).as_bch(),
        Err(Error::Invalid(_))
    ));
    // A section that ends after the file, a table that is too short, a relocation table that is
    // not made of words.
    assert!(changed(0x24, &[0xFF, 0xFF, 0, 0]).as_bch().is_err());
    assert!(changed(0x20, &[0x10, 0, 0, 0]).as_bch().is_err());
    let relocation = u32::from_le_bytes(good[0x34..0x38].try_into().unwrap());
    assert!(changed(0x34, &(relocation + 1).to_le_bytes())
        .as_bch()
        .is_err());
}

#[test]
fn a_texture_with_something_wrong_is_an_error() {
    let file = FILES[0].1;
    // The texture object: where the first dictionary value of the textures points.
    let bch = file.as_bch().unwrap();
    let entry = bch.dictionary(Kind::Textures).unwrap().entry(0).unwrap();
    let object = file.len() - entry.object().unwrap().size() as usize;
    let changed = |at: usize, value: &[u8]| {
        let mut bad = file.to_vec();
        bad[object + at..object + at + value.len()].copy_from_slice(value);
        bad
    };
    let first = |bad: &[u8]| {
        bad.as_bch()
            .unwrap()
            .textures()
            .unwrap()
            .next()
            .unwrap()
            .err()
    };
    assert!(first(&changed(0x18, &[14])).is_some());
    assert!(first(&changed(0, &[0xFF, 0xFF, 0xFF, 0x7F])).is_some());
    assert!(first(&changed(4, &[0xFF, 0xFF, 0xFF, 0xFF])).is_some());
    assert!(first(&changed(4, &[0x1, 0, 0, 0])).is_some());
    // The name is outside the file.
    let bad = changed(0x1C, &[0xF0, 0xFF, 0xFF, 0x7F]);
    let texture = bad
        .as_bch()
        .unwrap()
        .textures()
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert!(texture.name().is_err());
    assert!(texture.data(1).is_err());
}
