//! `sound.sdat` was written by ndspy, and `sound.fields` is what ndspy reads back from it. See
//! `tools/make_fixtures.py`.

use cartnip_core::{Confidence, Probe};
use cartnip_sdat::{name_to_string, Kind, Sdat, SdatExt};

const FILE: &[u8] = include_bytes!("../../../../testdata/sound.sdat");
const FIELDS: &str = include_str!("../../../../testdata/sound.fields");
const SWAR: &[u8] = include_bytes!("../../../../testdata/waves.swar");

fn kind(number: &str) -> Kind {
    Kind::ALL
        .into_iter()
        .find(|k| *k as u32 == number.parse().unwrap())
        .unwrap()
}

#[test]
fn entries_and_names_match_what_ndspy_reads() {
    let sdat = FILE.as_sdat().unwrap();
    let mut counts = [0; 8];
    for line in FIELDS.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let (kind, index) = (kind(f[0]), f[1].parse().unwrap());
        counts[kind as usize] += 1;
        let name = sdat.name(kind, index).unwrap();
        match f[2] {
            "-" => assert!(name.is_none(), "{line}"),
            text => assert_eq!(name_to_string(&name.unwrap()).unwrap(), text, "{line}"),
        }
        let entry = sdat.entry(kind, index).unwrap();
        match f[3] {
            "-" => assert!(entry.is_none(), "{line}"),
            tag => assert!(entry.unwrap().starts_with(tag.as_bytes()), "{line}"),
        }
    }
    for kind in Kind::ALL {
        assert_eq!(sdat.len(kind).unwrap(), counts[kind as usize], "{kind:?}");
        // One past the end is a missing slot, not an error.
        assert!(sdat.name(kind, counts[kind as usize]).unwrap().is_none());
        assert!(sdat.entry(kind, counts[kind as usize]).unwrap().is_none());
    }
    // The files are the ones ndspy saved, and two slots may share one.
    let wave = sdat.entry(Kind::WaveArchive, 0).unwrap().unwrap();
    assert!(wave.starts_with(SWAR));
    assert_eq!(sdat.entry(Kind::WaveArchive, 2).unwrap().unwrap(), wave);
    assert!(sdat.file_count().unwrap() >= 5);
    assert!(sdat.file(u16::MAX).is_err());
}

#[test]
fn probe_knows_the_archive() {
    assert_eq!(Sdat::probe(&FILE), Confidence::Certain);
    assert_eq!(Sdat::probe(&SWAR), Confidence::No);
}

#[test]
fn impossible_counts_are_rejected() {
    let mut file = FILE.to_vec();
    let word = |at: usize| u32::from_le_bytes(FILE[at..at + 4].try_into().unwrap()) as usize;
    let info = word(0x18);
    let sequences = info + word(info + 8);
    file[sequences..sequences + 4].fill(0xFF);
    assert!(file.as_sdat().unwrap().len(Kind::Sequence).is_err());
}

/// Every way in that does not panic or allocate much. Errors are fine.
fn walk(data: &[u8]) {
    let Ok(sdat) = data.as_sdat() else { return };
    let _ = sdat.file_count();
    for kind in Kind::ALL {
        let Ok(len) = sdat.len(kind) else { continue };
        // A count the block cannot hold is refused before anything is read.
        assert!(len <= data.len() / 4);
        for index in 0..len {
            if let Ok(Some(name)) = sdat.name(kind, index) {
                assert!(name.len() <= data.len());
                let _ = name_to_string(&name);
            }
            if let Ok(Some(entry)) = sdat.entry(kind, index) {
                assert!(entry.len() <= data.len());
            }
            let _ = sdat.info(kind, index);
        }
    }
}

#[test]
fn damaged_and_cut_archives_never_panic() {
    let word = |at: usize| u32::from_le_bytes(FILE[at..at + 4].try_into().unwrap()) as usize;
    // The blocks that parsing reads. Everything after them is the FILE block.
    let blocks = [0x10, 0x18, 0x20].map(|at| word(at) + word(at + 4));
    for end in 0..*blocks.iter().max().unwrap() {
        assert!(FILE[..end].as_sdat().is_err(), "cut at {end}");
    }
    for end in 0..FILE.len() {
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
fn names_that_are_not_utf8_are_replaced() {
    let name: &[u8] = b"a\xFFb";
    assert_eq!(name_to_string(&name).unwrap(), "a\u{FFFD}b");
}
