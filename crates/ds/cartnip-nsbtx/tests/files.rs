//! `textures.nsbtx` was written by ndspy 4.2.0, which read it back and drew all seven formats
//! (`textures.rgba`, 5 bits per channel, see `tools/make_fixtures.py`; its renderer is independent
//! of ours, including the colour mixing of compressed textures). `textures.info` lists what ndspy
//! found: names, formats, sizes, the transparent colour flag and the palettes. The decoded colours
//! agree exactly once widened from 5 bits to 8, except alpha of A3I5, which ndspy widens to 5 bits
//! differently from us (within 4 of 255 either way). Colours of fully transparent pixels are not
//! compared.
//!
//! Not compared with anything independent: which palette goes with a texture when no model says
//! so (`guess_palette` is a heuristic of ours), what happens when a palette is too short (ndspy
//! fails, we return transparent pixels), and real files: none were tried.

use cartnip_core::{Confidence, Probe};
use cartnip_nsbtx::{Nsbtx, NsbtxExt, TextureFormat};

const FILE: &[u8] = include_bytes!("../../../../testdata/textures.nsbtx");
const RGBA: &[u8] = include_bytes!("../../../../testdata/textures.rgba");
const INFO: &str = include_str!("../../../../testdata/textures.info");

struct Line {
    name: &'static str,
    format: u8,
    width: u16,
    height: u16,
    transparent: bool,
    palette: Option<&'static str>,
}

fn info() -> Vec<Line> {
    INFO.lines()
        .filter(|l| !l.starts_with("palette "))
        .map(|l| {
            let f: Vec<_> = l.split(' ').collect();
            Line {
                name: f[0],
                format: f[1].parse().unwrap(),
                width: f[2].parse().unwrap(),
                height: f[3].parse().unwrap(),
                transparent: f[4] == "1",
                palette: (f[5] != "-").then_some(f[5]),
            }
        })
        .collect()
}

fn widen(five: u8) -> u8 {
    five << 3 | five >> 2
}

#[test]
fn every_format_decodes_like_ndspy() {
    let file = FILE.as_nsbtx().unwrap();
    let tex0 = file.textures();
    let lines = info();
    assert_eq!(tex0.len(), lines.len());
    let mut formats: Vec<_> = lines.iter().map(|l| l.format).collect();
    formats.sort();
    assert_eq!(formats, [1, 2, 3, 4, 5, 6, 7]);
    let mut rest = RGBA;
    for (i, line) in lines.iter().enumerate() {
        let texture = tex0.texture(i).unwrap();
        assert_eq!(texture.name.to_str(), Some(line.name));
        assert_eq!(texture.format as u8, line.format);
        assert_eq!((texture.width, texture.height), (line.width, line.height));
        assert_eq!(texture.transparent_zero, line.transparent);
        let palette = line
            .palette
            .map(|p| tex0.find_palette(p.as_bytes()).unwrap().unwrap());
        let ours = tex0.decode(&texture, palette.as_ref()).unwrap();
        let count = usize::from(line.width) * usize::from(line.height);
        let (theirs, after) = rest.split_at(count * 4);
        rest = after;
        assert_eq!(ours.len(), count * 4, "{}", line.name);
        let mut transparent = 0;
        for (p, (o, t)) in ours.chunks(4).zip(theirs.chunks(4)).enumerate() {
            let what = format!("{} pixel {p}", line.name);
            let alpha = match texture.format {
                TextureFormat::A3I5 => {
                    let expected = i32::from(t[3]) * 255 / 31;
                    assert!((i32::from(o[3]) - expected).abs() <= 4, "{what}");
                    o[3]
                }
                TextureFormat::A5I3 => {
                    assert_eq!(u32::from(o[3]), u32::from(t[3]) * 255 / 31, "{what}");
                    o[3]
                }
                _ => {
                    assert_eq!(o[3], if t[3] == 0 { 0 } else { 255 }, "{what}");
                    assert!(t[3] == 0 || t[3] == 31, "{what}");
                    o[3]
                }
            };
            assert_eq!(alpha == 0, t[3] == 0, "{what}");
            if t[3] != 0 {
                assert_eq!(o[..3], [widen(t[0]), widen(t[1]), widen(t[2])], "{what}");
            } else {
                transparent += 1;
            }
        }
        // The fixture has transparent pixels where they are expected, and not everywhere.
        if matches!(line.format, 2 | 4 | 5 | 6 | 7) {
            assert!(transparent > 0 && transparent < count, "{}", line.name);
        }
    }
    assert!(rest.is_empty());
}

#[test]
fn lookup_and_palettes() {
    let file = FILE.as_nsbtx().unwrap();
    let tex0 = file.textures();
    assert!(!tex0.is_empty());
    let names: Vec<_> = INFO
        .lines()
        .filter_map(|l| l.strip_prefix("palette "))
        .collect();
    let palettes: Vec<_> = tex0
        .palettes()
        .map(|p| p.unwrap().name.to_str().unwrap().to_owned())
        .collect();
    assert_eq!(palettes, names);
    assert_eq!(tex0.textures().count(), tex0.len());

    let glass = tex0.find_texture(b"glass.1").unwrap().unwrap();
    assert_eq!(
        (glass.width, glass.height, glass.format),
        (16, 16, TextureFormat::A3I5)
    );
    // Frames of an animation share the palette without the number.
    assert_eq!(
        tex0.guess_palette(&glass).unwrap().unwrap().name.to_str(),
        Some("glass")
    );
    // Palettes are usually named after their texture, with `_pl` added.
    let many = tex0.find_texture(b"many").unwrap().unwrap();
    assert_eq!(
        tex0.guess_palette(&many).unwrap().unwrap().name.to_str(),
        Some("many_pl")
    );
    assert!(tex0.find_texture(b"nope").unwrap().is_none());
    assert!(tex0.find_palette(b"nope").unwrap().is_none());
    assert!(tex0.texture(tex0.len()).is_err());
    assert!(tex0.texture(usize::MAX).is_err());

    // Only the direct colour format can do without a palette.
    assert!(tex0.decode(&many, None).is_err());
    let photo = tex0.find_texture(b"photo").unwrap().unwrap();
    assert!(tex0.decode(&photo, None).is_ok());
}

#[test]
fn other_files_are_rejected() {
    assert!(include_bytes!("../../../../testdata/sprite4.nclr")
        .as_nsbtx()
        .is_err());
    assert!(FILE[..0x10].as_nsbtx().is_err());
    assert_eq!(Nsbtx::probe(&FILE), Confidence::Certain);
    assert_eq!(Nsbtx::probe(&&FILE[..0x30]), Confidence::No);
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    let Ok(file) = data.as_nsbtx() else { return };
    let tex0 = file.textures();
    assert!(tex0.len() <= 255);
    let palettes: Vec<_> = tex0.palettes().filter_map(Result::ok).collect();
    for texture in tex0.textures().filter_map(Result::ok) {
        let mut tries = vec![None];
        tries.extend(palettes.iter().map(Some));
        tries.push(
            tex0.guess_palette(&texture)
                .ok()
                .flatten()
                .as_ref()
                .map(|_| &palettes[0]),
        );
        for palette in tries {
            if let Ok(pixels) = tex0.decode(&texture, palette) {
                let count = usize::from(texture.width) * usize::from(texture.height);
                assert_eq!(pixels.len(), count * 4);
                // Nothing is made out of thin air: at most 16 output bytes per byte of file.
                assert!(pixels.len() <= data.len() * 16 + 64);
            }
        }
        let _ = tex0.find_texture(texture.name.as_bytes());
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for i in 0..FILE.len() {
        for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, FILE[i] ^ 0x55] {
            let mut damaged = FILE.to_vec();
            damaged[i] = value;
            use_it(&damaged);
        }
    }
    for len in 0..=FILE.len() {
        use_it(&FILE[..len]);
    }
}
