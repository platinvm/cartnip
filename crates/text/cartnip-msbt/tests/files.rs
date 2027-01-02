//! Every file was written by PylibMS 6.1.8 and read back by it, see `tools/make_fixtures.py`; the `*.dump`
//! beside it is what was put in. Not tried on real files.

use cartnip_core::{Confidence, Probe, Result};
use cartnip_msbt::{Encoding, Msbt, MsbtExt, Part};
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
    "le16.msbt",
    "be16.msbt",
    "le8.v4.msbt",
    "be8.msbt",
    "be32.v4.msbt",
    "le32.msbt",
    "nli1.msbt",
    "nli1.be.msbt",
    "many.msbt",
    "one_slot.msbt",
    "many_slots.msbt",
    "empty.msbt",
    "blank.msbt",
    "offsets.msbt",
    "other.msbt",
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn probe(data: &[u8]) -> Confidence {
    <Msbt<&[u8]> as Probe<&[u8]>>::probe(&data)
}

/// The dump of a file, from this crate.
fn dump(data: &[u8]) -> Result<String> {
    let file = data.as_msbt()?;
    let labels = file.labels()?;
    let mut out = format!(
        "msbt big {} encoding {} version {} slots {}\n",
        u8::from(file.is_big_endian()),
        match file.encoding() {
            Encoding::Utf8 => 0,
            Encoding::Utf16 => 1,
            Encoding::Utf32 => 2,
            _ => unreachable!("a new encoding"),
        },
        file.version(),
        labels.as_ref().map_or(0, |l| l.slot_count())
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
    // The name of each message, by index.
    let mut names: Vec<(u32, String)> = vec![];
    if let Some(labels) = &labels {
        for label in labels.iter() {
            let label = label?;
            names.push((label.index, hex(label.name)));
        }
    }
    if let Some(numbers) = file.number_labels()? {
        for i in 0..numbers.len() {
            let (number, index) = numbers.get(i)?;
            names.push((index, hex(number.to_string().as_bytes())));
        }
    }
    names.sort();
    let messages = file.messages()?;
    let attributes = file.attributes()?;
    let styles = file.words(b"TSY1")?;
    for (index, name) in names {
        let _ = writeln!(out, "entry {index} {name}");
        let raw = messages.as_ref().unwrap().get(index as usize)?;
        let mut text = String::new();
        for part in file.parts(raw) {
            match part? {
                Part::Char(c) => text.push(c),
                Part::Tag(tag) => {
                    if !text.is_empty() {
                        let _ = writeln!(out, "  text {}", hex(text.as_bytes()));
                        text.clear();
                    }
                    if tag.closing {
                        let _ = writeln!(out, "  close {} {}", tag.group, tag.index);
                    } else {
                        let _ = writeln!(
                            out,
                            "  open {} {} {}",
                            tag.group,
                            tag.index,
                            hex(tag.params)
                        );
                    }
                }
                _ => unreachable!("a new kind of part"),
            }
        }
        if !text.is_empty() {
            let _ = writeln!(out, "  text {}", hex(text.as_bytes()));
        }
        if let Some(attributes) = &attributes {
            let _ = writeln!(out, "  attr {}", hex(attributes.get(index as usize)?));
        }
        if let Some(styles) = &styles {
            let _ = writeln!(out, "  style {}", styles.get(index as usize)?);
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
fn labels_are_found_by_their_hash() {
    for (name, data, _) in FILES {
        let file = data.as_msbt().unwrap();
        let Some(labels) = file.labels().unwrap() else {
            continue;
        };
        let messages = file.messages().unwrap().unwrap();
        let mut count = 0;
        for label in labels.iter() {
            let label = label.unwrap();
            assert_eq!(
                labels.find(label.name).unwrap(),
                Some(label.index),
                "{name}"
            );
            assert_eq!(
                file.message(label.name).unwrap().unwrap(),
                messages.get(label.index as usize).unwrap()
            );
            count += 1;
        }
        assert_eq!(count, messages.len(), "{name}");
        assert_eq!(labels.find(b"missing label").unwrap(), None);
        assert_eq!(labels.find(b"").unwrap(), None);
        assert_eq!(file.message(b"missing label").unwrap(), None);
    }
}

#[test]
fn numbers_are_found() {
    let data = FILES.iter().find(|f| f.0 == "nli1.msbt").unwrap().1;
    let file = data.as_msbt().unwrap();
    let numbers = file.number_labels().unwrap().unwrap();
    assert_eq!(numbers.len(), 6);
    assert_eq!(numbers.find(4_294_967_295).unwrap(), Some(2));
    assert_eq!(numbers.find(5).unwrap(), None);
    assert!(numbers.get(6).is_err());
    assert!(file.labels().unwrap().is_none());
    assert_eq!(file.message(b"0").unwrap(), None);
}

#[test]
fn the_pieces_are_borrowed_from_the_file() {
    let data = FILES[0].1;
    let file = data.as_msbt().unwrap();
    let raw = file.message(b"second").unwrap().unwrap();
    let at = raw.as_ptr() as usize - data.as_ptr() as usize;
    assert!(at + raw.len() <= data.len());
    // 11 characters, 2 of them (emoji) in two units each.
    assert_eq!(raw.len(), 13 * 2);
    let parts: Vec<_> = file.parts(raw).collect::<Result<_>>().unwrap();
    assert_eq!(parts.len(), 11);
    assert_eq!(parts[3], Part::Char('\u{e9}'));
    assert_eq!(*parts.last().unwrap(), Part::Char('\u{10348}'));
    let attributes = file.attributes().unwrap().unwrap();
    assert_eq!(attributes.record_size(), 4);
    assert_eq!(attributes.len(), 6);
    assert!(attributes.rest().unwrap().is_empty());
    assert!(attributes.get(6).is_err());
    let styles = file.words(b"TSY1").unwrap().unwrap();
    assert_eq!((styles.len(), styles.is_empty()), (6, false));
    assert!(styles.get(6).is_err());
    assert!(file.words(b"NOPE").unwrap().is_none());
    assert!(file.messages().unwrap().unwrap().get(6).is_err());
    assert!(file.messages().unwrap().unwrap().get(usize::MAX).is_err());
}

#[test]
fn unknown_sections_are_there() {
    let data = FILES.iter().find(|f| f.0 == "other.msbt").unwrap().1;
    let file = data.as_msbt().unwrap();
    assert_eq!(file.section(b"ZZZ1").unwrap().unwrap(), b"some data");
    assert_eq!(file.section(b"YYY2").unwrap().unwrap(), b"");
    assert_eq!(file.section(b"XXX3").unwrap(), None);
    assert_eq!(file.sections().count(), 4);
    let offsets = FILES.iter().find(|f| f.0 == "offsets.msbt").unwrap().1;
    let words = offsets.as_msbt().unwrap().words(b"ATO1").unwrap().unwrap();
    assert_eq!(
        (
            words.get(0).unwrap(),
            words.get(1).unwrap(),
            words.get(2).unwrap()
        ),
        (0, 0xFFFF_FFFF, 2)
    );
}

// Damaged files.

/// Reads everything a caller could. Says whether something failed.
fn survive(data: &[u8]) -> bool {
    let Ok(file) = data.as_msbt() else {
        return true;
    };
    let _ = probe(data);
    let mut failed = false;
    for section in file.sections() {
        failed |= section.is_err();
    }
    if let Ok(Some(messages)) = file.messages() {
        // Only the ends when it claims to be long.
        let n = messages.len();
        for i in (0..n.min(50)).chain(n.saturating_sub(50)..n) {
            match messages.get(i) {
                Ok(raw) => {
                    let mut it = file.parts(raw);
                    failed |= it.any(|p| p.is_err());
                }
                Err(_) => failed = true,
            }
        }
    }
    if let Ok(Some(labels)) = file.labels() {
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
        let _ = labels.find(b"first");
        let _ = labels.find(b"label_001_x");
    }
    if let Ok(Some(numbers)) = file.number_labels() {
        let _ = numbers.find(7);
        let _ = numbers.get(0);
    }
    if let Ok(Some(attributes)) = file.attributes() {
        let _ = attributes.get(0);
        let _ = attributes.rest();
    }
    let _ = file.words(b"TSY1").map(|w| w.map(|w| w.get(0)));
    let _ = file.message(b"first");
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
        "le16.msbt",
        "be32.v4.msbt",
        "nli1.msbt",
        "offsets.msbt",
        "other.msbt",
        "blank.msbt",
    ] {
        let data = FILES.iter().find(|f| f.0 == name).unwrap().1;
        let mut spots: Vec<usize> = (0..0x20).step_by(4).collect();
        // Each section: its size, and the first words of its body.
        let file = data.as_msbt().unwrap();
        let mut at = 0x20;
        for section in file.sections() {
            let section = section.unwrap();
            spots.extend(
                [at + 4, at + 16, at + 20, at + 24, at + 28]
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
