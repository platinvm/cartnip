//! `test.exefs` is synthetic, written by `tools/make_fixtures.py`. pyctr 0.7.6 read it back there,
//! compared the contents, and wrote the name, place, size and hash of every file to
//! `test.exefs.fields`.

use cartnip_core::{Confidence, Probe};
use cartnip_exefs::{Exefs, ExefsExt};

const EXEFS: &[u8] = include_bytes!("../../../../testdata/test.exefs");
const FIELDS: &str = include_str!("../../../../testdata/test.exefs.fields");

#[test]
fn files_like_pyctr() {
    let file = EXEFS; // one address: a constant may have several
    let exefs = file.as_exefs().unwrap();
    let found: Vec<String> = exefs
        .entries()
        .map(|entry| {
            let name = core::str::from_utf8(entry.name()).unwrap();
            let data = exefs.data(&entry).unwrap();
            assert_eq!(exefs.file(name).unwrap(), Some(data));
            let at = data.as_ptr() as usize - file.as_ptr() as usize;
            let hash: String = entry.hash().iter().map(|b| format!("{b:02x}")).collect();
            format!("{name} {at} {} {hash}", entry.size())
        })
        .collect();
    assert_eq!(found, FIELDS.lines().collect::<Vec<_>>());
    assert_eq!(exefs.file("missing").unwrap(), None);
    assert_eq!(exefs.file(".cod").unwrap(), None);
}

#[test]
fn what_cannot_be_an_exefs() {
    let with = |at: usize, value: u8| {
        let mut file = EXEFS.to_vec();
        file[at] = value;
        file
    };
    for (at, value) in [(0, 0), (0, b' '), (7, b'x'), (8, 1)] {
        assert!(with(at, value).as_slice().as_exefs().is_err(), "{at}");
    }
    assert!((&EXEFS[..0x1FF]).as_exefs().is_err());
}

#[test]
fn probes() {
    assert_eq!(Exefs::probe(&EXEFS), Confidence::Likely);
    // A file that does not fit, a header with no files, and reserved bytes that are used.
    assert_eq!(Exefs::probe(&&EXEFS[..0x400]), Confidence::No);
    assert_eq!(Exefs::probe(&&[0; 0x200][..]), Confidence::No);
    let mut file = EXEFS.to_vec();
    file[0xA0] = 1;
    assert_eq!(Exefs::probe(&file.as_slice()), Confidence::No);
}

fn use_it(data: &[u8]) {
    let _ = Exefs::probe(&data);
    let Ok(exefs) = data.as_exefs() else { return };
    for entry in exefs.entries() {
        let _ = (entry.name(), entry.hash());
        if let Ok(part) = exefs.data(&entry) {
            assert_eq!(part.len() as u64, u64::from(entry.size()));
        }
    }
    let _ = exefs.file(".code");
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    let mut damaged = EXEFS.to_vec();
    // Only the header is read, so damage all of it.
    for i in 0..0x200 {
        for value in [0x00, 0x01, 0x20, 0x7F, 0x80, 0xFF, EXEFS[i] ^ 0x55] {
            damaged[i] = value;
            use_it(&damaged);
        }
        damaged[i] = EXEFS[i];
    }
    for len in 0..=EXEFS.len() {
        use_it(&EXEFS[..len]);
    }
}
