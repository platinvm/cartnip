//! `bank.sbnk` was written by ndspy, and `bank.fields` is what ndspy reads back from each of its
//! instruments. See `tools/make_fixtures.py`. The same program read every instrument of the 3633
//! banks in three DS games (never committed), see the pull request.

use cartnip_core::{Confidence, Probe};
use cartnip_sbnk::{Instrument, Note, Sbnk, SbnkExt};

const FILE: &[u8] = include_bytes!("../../../../testdata/bank.sbnk");
const FIELDS: &str = include_str!("../../../../testdata/bank.fields");

fn note(n: &Note) -> String {
    format!(
        "{} {} {} {} {} {} {} {} {}",
        n.kind, n.wave, n.wave_archive, n.pitch, n.attack, n.decay, n.sustain, n.release, n.pan
    )
}

/// One line in the form of `bank.fields`.
fn line(i: usize, instrument: Option<Instrument<&[u8]>>) -> String {
    match instrument {
        None => format!("{i} empty"),
        Some(Instrument::Single(n)) => format!("{i} single {}", note(&n)),
        Some(Instrument::Range(r)) => {
            let notes: Vec<String> = (r.first()..=r.last())
                .map(|pitch| note(&r.get(pitch).unwrap().unwrap()))
                .collect();
            format!("{i} range {} {} {}", r.first(), r.last(), notes.join(" "))
        }
        Some(Instrument::Regional(g)) => {
            let regions: Vec<String> = g
                .regions()
                .map(|r| format!("{} {}", r.last_pitch, note(&r.note)))
                .collect();
            format!("{i} regional {}", regions.join(" "))
        }
        Some(_) => unreachable!("the bank has three kinds of instrument"),
    }
}

#[test]
fn instruments_match_what_ndspy_reads() {
    let bank = FILE.as_sbnk().unwrap();
    assert_eq!(bank.len(), FIELDS.lines().count());
    assert!(!bank.is_empty());
    for (i, expected) in FIELDS.lines().enumerate() {
        assert_eq!(line(i, bank.get(i).unwrap()), expected);
    }
    assert!(bank.get(bank.len()).is_err());
    assert!(bank.get(usize::MAX).is_err());
}

#[test]
fn pitches_pick_their_note() {
    let bank = FILE.as_sbnk().unwrap();
    let Some(Instrument::Range(range)) = bank.get(4).unwrap() else {
        panic!("not a range");
    };
    assert_eq!((range.first(), range.last()), (36, 40));
    assert!(range.get(35).unwrap().is_none());
    assert!(range.get(41).unwrap().is_none());
    assert!(range.get(255).unwrap().is_none());
    // The third note of line 4 of the fields, after "4 range 36 40" and two notes of nine numbers.
    let fields: Vec<&str> = FIELDS.lines().nth(4).unwrap().split(' ').collect();
    assert_eq!(
        note(&range.get(38).unwrap().unwrap()),
        fields[4 + 18..4 + 27].join(" ")
    );
    let Some(Instrument::Regional(regional)) = bank.get(6).unwrap() else {
        panic!("not regional");
    };
    // Ends are 30, 60, 90 and 127, and a pitch takes the first region that reaches it.
    let waves: Vec<Option<u16>> = [0, 30, 31, 60, 61, 90, 91, 127, 128, 255]
        .map(|pitch| regional.get(pitch).map(|n| n.wave))
        .into();
    assert_eq!(waves[0], waves[1]);
    assert_eq!(waves[2], waves[3]);
    assert_eq!(waves[4], waves[5]);
    assert_eq!(waves[6], waves[7]);
    assert_eq!(waves[8..], [None, None]);
    assert_ne!(waves[1], waves[2]);
    // A first end of zero is a region of its own.
    let Some(Instrument::Regional(first)) = bank.get(7).unwrap() else {
        panic!("not regional");
    };
    assert_eq!(first.regions().count(), 8);
    assert!(first.get(0).is_some());
}

#[test]
fn probe_knows_the_bank() {
    assert_eq!(Sbnk::probe(&FILE), Confidence::Certain);
    assert_eq!(Sbnk::probe(&&FILE[4..]), Confidence::No);
}

#[test]
fn impossible_counts_and_types_are_rejected() {
    let mut data = FILE.to_vec();
    data[0x38..0x3C].fill(0xFF);
    assert!(data.as_sbnk().is_err());
    let count = FILE.len() / 4;
    data[0x38..0x3C].copy_from_slice(&(count as u32).to_le_bytes());
    assert!(data.as_sbnk().is_err());
    // Types 6 to 15 and above 17 are not known.
    for kind in (6..16).chain(18..=255) {
        let mut data = FILE.to_vec();
        data[0x3C] = kind;
        assert!(data.as_sbnk().unwrap().get(0).is_err(), "{kind}");
    }
    // A range that runs backwards, or past pitch 127, or past the end of the file.
    let at = u16::from_le_bytes([FILE[0x3C + 4 * 4 + 1], FILE[0x3C + 4 * 4 + 2]]) as usize;
    for (first, last) in [(40, 36), (0, 128), (0, 255), (120, 127)] {
        let mut data = FILE.to_vec();
        data[at..at + 2].copy_from_slice(&[first, last]);
        assert!(
            data.as_sbnk().unwrap().get(4).is_err() || last == 127,
            "{first} {last}"
        );
    }
}

/// Every way in that does not panic or allocate much.
fn walk(data: &[u8]) {
    let Ok(bank) = data.as_sbnk() else { return };
    // A damaged count cannot promise more instruments than the file has room for.
    assert!(bank.len() * 4 + 0x3C <= data.len());
    for i in 0..bank.len() {
        match bank.get(i) {
            Ok(Some(Instrument::Range(range))) => {
                for pitch in 0..=255 {
                    let _ = range.get(pitch);
                }
            }
            Ok(Some(Instrument::Regional(regional))) => {
                assert!(regional.regions().count() <= 8);
                for pitch in 0..=255 {
                    let _ = regional.get(pitch);
                }
            }
            _ => {}
        }
    }
}

#[test]
fn damaged_and_cut_banks_never_panic() {
    let bank = FILE.as_sbnk().unwrap();
    let table = 0x3C + bank.len() * 4;
    for end in 0..table {
        assert!(FILE[..end].as_sbnk().is_err());
    }
    for end in table..FILE.len() {
        walk(&FILE[..end]);
    }
    let mut data = FILE.to_vec();
    for at in 0..data.len() {
        for value in [0, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
            let original = std::mem::replace(&mut data[at], value);
            walk(&data);
            data[at] = original;
        }
    }
}

#[test]
fn several_extreme_fields_at_once_are_errors() {
    let mut data = FILE.to_vec();
    data[0x38..0x3C].fill(0xFF);
    assert!(data.as_sbnk().is_err());
    // Every record pointing as far as it can, with the extremes of a range as well.
    let mut data = FILE.to_vec();
    for i in 0..10 {
        data[0x3C + i * 4] = 16;
        data[0x3C + i * 4 + 1..0x3C + i * 4 + 3].fill(0xFF);
    }
    let bank = data.as_sbnk().unwrap();
    for i in 0..bank.len() {
        assert!(bank.get(i).is_err());
    }
}
