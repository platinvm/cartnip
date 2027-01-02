//! Every file was written by Jungle 0.0.14 or PylibMS 6.1.8 and read back by them, see
//! `tools/make_fixtures.py`; the `*.dump` beside it is what was put in. Not tried on real files.

use cartnip_core::{Confidence, Error, Probe, Result};
use cartnip_msbp::{Encoding, Kind, Msbp, MsbpExt};
use std::fmt::Write;

macro_rules! files {
    ($($name:literal),* $(,)?) => {
        &[$((
            $name,
            include_bytes!(concat!("../../../../testdata/", $name)) as &[u8],
            include_str!(concat!("../../../../testdata/", $name, ".dump")),
        )),*]
    };
}

const FILES: &[(&str, &[u8], &str)] = files![
    "jungle.le.v3.msbp",
    "jungle.be.v4.msbp",
    "jungle.le.v4.msbp",
    "jungle.be.v3.msbp",
    "pylib.le16.v3.msbp",
    "pylib.be16.v4.msbp",
    "pylib.be32.v3.msbp",
    "pylib.le8.v3.msbp",
    "pylib.be8.v4.msbp",
    "pylib.only_colors.msbp",
    "pylib.only_attributes.msbp",
    "pylib.only_tags.msbp",
    "pylib.only_styles.msbp",
    "pylib.only_files.msbp",
    "pylib.only_nothing.msbp",
    "pylib.only_no_colors.msbp",
    "pylib.only_no_enum.msbp",
    "pylib.fonts.msbp",
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn probe(data: &[u8]) -> Confidence {
    <Msbp<&[u8]> as Probe<&[u8]>>::probe(&data)
}

/// A string in the encoding of the file, as UTF-8.
fn utf8(file: &Msbp<&[u8]>, raw: &[u8]) -> Vec<u8> {
    let big = file.is_big_endian();
    match file.encoding() {
        Encoding::Utf8 => raw.to_vec(),
        Encoding::Utf16 => {
            assert_eq!(raw.len() % 2, 0);
            let units = raw.chunks(2).map(|c| {
                if big {
                    u16::from_be_bytes([c[0], c[1]])
                } else {
                    u16::from_le_bytes([c[0], c[1]])
                }
            });
            char::decode_utf16(units)
                .map(|c| c.unwrap())
                .collect::<String>()
                .into_bytes()
        }
        Encoding::Utf32 => {
            assert_eq!(raw.len() % 4, 0);
            raw.chunks(4)
                .map(|c| {
                    let n = if big {
                        u32::from_be_bytes([c[0], c[1], c[2], c[3]])
                    } else {
                        u32::from_le_bytes([c[0], c[1], c[2], c[3]])
                    };
                    char::from_u32(n).unwrap()
                })
                .collect::<String>()
                .into_bytes()
        }
        _ => unreachable!("a new encoding"),
    }
}

/// The names of the items of a table of labels, by index of the item.
fn names(labels: Option<cartnip_msbp::Labels<&[u8]>>, count: usize) -> Result<Vec<String>> {
    let mut out = vec![String::new(); count];
    if let Some(labels) = labels {
        for label in labels.iter() {
            let label = label?;
            let slot = out
                .get_mut(label.index as usize)
                .ok_or(Error::Invalid("label of no item"))?;
            *slot = hex(label.name);
        }
    }
    Ok(out)
}

/// The dump of a file, from this crate.
fn dump(data: &[u8]) -> Result<String> {
    let file = data.as_msbp()?;
    let h = |raw: &[u8]| hex(&utf8(&file, raw));
    let mut out = format!(
        "msbp big {} encoding {} version {}\n",
        u8::from(file.is_big_endian()),
        match file.encoding() {
            Encoding::Utf8 => 0,
            Encoding::Utf16 => 1,
            Encoding::Utf32 => 2,
            _ => unreachable!("a new encoding"),
        },
        file.version()
    );
    for section in file.sections() {
        let section = section?;
        let _ = writeln!(
            out,
            "section {} {}",
            String::from_utf8_lossy(&section.kind),
            section.body.len()
        );
    }
    if let Some(colors) = file.colors()? {
        let names = names(file.labels(b"CLB1")?, colors.len())?;
        for (i, name) in names.iter().enumerate() {
            let _ = writeln!(out, "color {i} {name} {}", hex(&colors.get(i)?));
        }
    }
    if let Some(attributes) = file.attributes()? {
        let names = names(file.labels(b"ALB1")?, attributes.len())?;
        for (i, name) in names.iter().enumerate() {
            let a = attributes.get(i)?;
            let _ = writeln!(
                out,
                "attribute {i} {name} type {} offset {}",
                a.kind.code(),
                a.offset
            );
            if a.kind == Kind::Enum {
                let values = file.attribute_enum(a.enum_index)?;
                for v in 0..values.len() {
                    let _ = writeln!(out, "  value {}", h(values.get(v)?));
                }
            }
        }
    }
    if let Some(groups) = file.tag_groups()? {
        let tags = file.tags()?.unwrap();
        let parameters = file.parameters()?.unwrap();
        let strings = file.tag_strings()?.unwrap();
        for i in 0..groups.len() {
            let group = groups.get(i)?;
            let _ = writeln!(out, "group {i} id {} {}", group.id, h(group.name));
            for t in 0..group.tags.len() {
                let tag = tags.get(group.tags.get(t)?.into())?;
                let _ = writeln!(out, "  tag {}", h(tag.name));
                for p in 0..tag.parameters.len() {
                    let p = parameters.get(tag.parameters.get(p)?.into())?;
                    let _ = writeln!(out, "    parameter {} type {}", h(p.name), p.kind.code());
                    for v in 0..p.values.len() {
                        let value = strings.get(p.values.get(v)?.into())?;
                        let _ = writeln!(out, "      value {}", h(value));
                    }
                }
            }
        }
    }
    if let Some(styles) = file.styles()? {
        let names = names(file.labels(b"SLB1")?, styles.len())?;
        let some = |n: Option<u32>| n.map_or("-".to_string(), |n| n.to_string());
        for (i, name) in names.iter().enumerate() {
            let s = styles.get(i)?;
            let _ = writeln!(
                out,
                "style {i} {name} {} {} {} {}",
                s.region_width,
                s.line_number,
                some(s.font_index),
                some(s.color_index)
            );
        }
    }
    if let Some(files) = file.source_files()? {
        for i in 0..files.len() {
            let _ = writeln!(out, "file {}", h(files.get(i)?));
        }
    }
    if let Some(fonts) = file.fonts()? {
        for font in fonts {
            let _ = writeln!(out, "font {}", h(font?));
        }
    }
    Ok(out)
}

#[test]
fn every_file_is_what_was_put_in() {
    for (name, data, want) in FILES {
        assert_eq!(
            dump(data).map_err(|e| format!("{name}: {e}")).unwrap(),
            *want,
            "{name}"
        );
        assert_eq!(probe(data), Confidence::Certain, "{name}");
    }
}

#[test]
fn getters_refuse_what_is_not_there() {
    let data = FILES[0].1;
    let file = data.as_msbp().unwrap();
    assert!(file.colors().unwrap().unwrap().get(3).is_err());
    assert!(file.attributes().unwrap().unwrap().get(5).is_err());
    assert!(file.tag_groups().unwrap().unwrap().get(3).is_err());
    assert!(file.tags().unwrap().unwrap().get(6).is_err());
    assert!(file.parameters().unwrap().unwrap().get(6).is_err());
    assert!(file.tag_strings().unwrap().unwrap().get(5).is_err());
    assert!(file.styles().unwrap().unwrap().get(3).is_err());
    assert!(file.source_files().unwrap().unwrap().get(3).is_err());
    assert!(file.attribute_enum(2).is_err());
    assert!(file.fonts().unwrap().is_none());
    assert!(file.section(b"NOPE").unwrap().is_none());
    assert!(file.labels(b"NOPE").unwrap().is_none());
    assert!(file.tags().unwrap().unwrap().get(usize::MAX).is_err());
    // Version 3 has no stored ids: they are the indices.
    let groups = file.tag_groups().unwrap().unwrap();
    assert_eq!(groups.get(2).unwrap().id, 2);
    let v4 = FILES[1].1.as_msbp().unwrap();
    assert_eq!(v4.tag_groups().unwrap().unwrap().get(2).unwrap().id, 3);
}

#[test]
fn the_pieces_are_borrowed_from_the_file() {
    let data = FILES[1].1;
    let file = data.as_msbp().unwrap();
    let groups = file.tag_groups().unwrap().unwrap();
    let name = groups.get(1).unwrap().name;
    assert_eq!(name, b"Control");
    let at = name.as_ptr() as usize - data.as_ptr() as usize;
    assert!(at + name.len() <= data.len());
}

// Damaged files.

/// Reads everything a caller could. Says whether something failed.
fn survive(data: &[u8]) -> bool {
    let Ok(file) = data.as_msbp() else {
        return true;
    };
    let _ = probe(data);
    let mut failed = false;
    for section in file.sections() {
        failed |= section.is_err();
    }
    for kind in [b"CLB1", b"ALB1", b"SLB1"] {
        match file.labels(kind) {
            Ok(Some(labels)) => {
                let mut seen = 0u64;
                for label in labels.iter() {
                    seen += 1;
                    if label.is_err() {
                        failed = true;
                        break;
                    }
                }
                // Groups that do not overlap: no more labels than bytes.
                assert!(seen <= data.len() as u64, "{seen}");
                let _ = labels.find(b"Red");
            }
            Ok(None) => {}
            Err(_) => failed = true,
        }
    }
    // Every getter reads at most a few of the first and last items of what it claims to have.
    fn ends(n: usize) -> impl Iterator<Item = usize> {
        (0..n.min(20)).chain(n.saturating_sub(20).max(20)..n)
    }
    match file.colors() {
        Ok(Some(c)) => ends(c.len()).for_each(|i| failed |= c.get(i).is_err()),
        Ok(None) => {}
        Err(_) => failed = true,
    }
    match file.attributes() {
        Ok(Some(a)) => ends(a.len()).for_each(|i| match a.get(i) {
            Ok(a) => failed |= file.attribute_enum(a.enum_index).is_err(),
            Err(_) => failed = true,
        }),
        Ok(None) => {}
        Err(_) => failed = true,
    }
    match file.tag_groups() {
        Ok(Some(g)) => ends(g.len()).for_each(|i| match g.get(i) {
            Ok(g) => ends(g.tags.len()).for_each(|t| {
                let _ = g
                    .tags
                    .get(t)
                    .map(|t| file.tags().map(|x| x.map(|x| x.get(t.into()))));
            }),
            Err(_) => failed = true,
        }),
        Ok(None) => {}
        Err(_) => failed = true,
    }
    match file.tags() {
        Ok(Some(t)) => ends(t.len()).for_each(|i| match t.get(i) {
            Ok(t) => ends(t.parameters.len()).for_each(|p| {
                let _ = t
                    .parameters
                    .get(p)
                    .map(|p| file.parameters().map(|x| x.map(|x| x.get(p.into()))));
            }),
            Err(_) => failed = true,
        }),
        Ok(None) => {}
        Err(_) => failed = true,
    }
    match file.parameters() {
        Ok(Some(p)) => ends(p.len()).for_each(|i| match p.get(i) {
            Ok(p) => ends(p.values.len()).for_each(|v| {
                let _ = p
                    .values
                    .get(v)
                    .map(|v| file.tag_strings().map(|x| x.map(|x| x.get(v.into()))));
            }),
            Err(_) => failed = true,
        }),
        Ok(None) => {}
        Err(_) => failed = true,
    }
    for strings in [file.tag_strings(), file.source_files()] {
        match strings {
            Ok(Some(s)) => ends(s.len()).for_each(|i| failed |= s.get(i).is_err()),
            Ok(None) => {}
            Err(_) => failed = true,
        }
    }
    match file.styles() {
        Ok(Some(s)) => ends(s.len()).for_each(|i| failed |= s.get(i).is_err()),
        Ok(None) => {}
        Err(_) => failed = true,
    }
    match file.fonts() {
        Ok(Some(fonts)) => failed |= fonts.take(1000).any(|f| f.is_err()),
        Ok(None) => {}
        Err(_) => failed = true,
    }
    failed
}

/// Every byte to a few values, every length cut. Big files only at a sample of their bytes.
#[test]
fn damaged_and_cut_files_never_panic() {
    let (mut refused, mut read) = (0, 0);
    for (_, data, _) in FILES {
        let step = if data.len() > 1500 { 53 } else { 1 };
        for at in (0..data.len()).step_by(step).chain(0..data.len().min(0x60)) {
            for value in [0x00, 0x01, 0x03, 0x7F, 0x80, 0xFE, 0xFF] {
                let mut copy = data.to_vec();
                copy[at] = value;
                *if survive(&copy) {
                    &mut refused
                } else {
                    &mut read
                } += 1;
            }
        }
        for len in (0..data.len())
            .step_by(step)
            .chain(data.len().saturating_sub(64)..data.len())
        {
            survive(&data[..len]);
        }
    }
    assert!(refused > 500 && read > 500, "{refused} {read}");
}

/// Two words at once, each to an extreme: the header, and the first words of every section.
#[test]
fn two_extreme_words_at_once_never_panic() {
    const WORDS: [[u8; 4]; 5] = [
        [0xFF; 4],
        [0xFF, 0xFF, 0, 0],
        [0, 0, 0xFF, 0xFF],
        [0, 0, 0, 0x80],
        [0x80, 0, 0, 0],
    ];
    for name in [
        "jungle.le.v3.msbp",
        "pylib.be16.v4.msbp",
        "pylib.fonts.msbp",
    ] {
        let data = FILES.iter().find(|f| f.0 == name).unwrap().1;
        let mut spots: Vec<usize> = (0..0x20).step_by(4).collect();
        // Each section: its size, and the first words of its body, with the offsets that follow.
        let file = data.as_msbp().unwrap();
        let mut at = 0x20;
        for section in file.sections() {
            let section = section.unwrap();
            spots.extend(
                [at + 4, at + 16, at + 20, at + 24, at + 28, at + 32]
                    .into_iter()
                    .filter(|s| s + 4 <= data.len()),
            );
            at = (at + 16 + section.body.len()).next_multiple_of(16);
        }
        for (i, &p) in spots.iter().enumerate() {
            for &q in &spots[i + 1..] {
                for a in WORDS {
                    for b in WORDS {
                        let mut copy = data.to_vec();
                        copy[p..p + 4].copy_from_slice(&a);
                        copy[q..q + 4].copy_from_slice(&b);
                        survive(&copy);
                    }
                }
            }
        }
    }
}
