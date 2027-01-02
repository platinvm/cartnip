//! `nitro.narc` was written by ndspy 4.2.0, see `tools/make_fixtures.py`, which also makes ndspy
//! read it back. A NARC is a file of the kind this crate reads: a 16-byte header and tagged
//! sections (`BTAF`, `BTNF`, `GMIF`). The files ndspy found inside are in `nitro.files`, and the
//! test cuts them out of the sections, with the table in `BTAF`, and compares them. The crate
//! that reads NARC will do this for real; here it only shows that the sections are found at the
//! right places. Not tried on real files.

use cartnip_nitro::{payload, NitroFile};

const NARC: &[u8] = include_bytes!("../../../../testdata/nitro.narc");
const FILES: &[u8] = include_bytes!("../../../../testdata/nitro.files");

fn expected() -> Vec<&'static [u8]> {
    let mut rest = FILES;
    let mut files = vec![];
    while !rest.is_empty() {
        let len = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
        files.push(&rest[4..4 + len]);
        rest = &rest[4 + len..];
    }
    files
}

#[test]
fn finds_what_ndspy_wrote() {
    let file = NitroFile::parse(NARC, b"NARC").unwrap();
    assert_eq!(file.magic(), *b"NARC");
    assert_eq!(file.version(), 1); // what ndspy writes for a NARC
    let tags: Vec<_> = file.sections().map(|s| s.unwrap().magic).collect();
    assert_eq!(tags, [*b"BTAF", *b"BTNF", *b"GMIF"]);

    let table = file.require(b"BTAF").unwrap();
    let data = file.require(b"GMIF").unwrap();
    let count = u16::from_le_bytes([table[0], table[1]]) as usize;
    let want = expected();
    assert_eq!(count, want.len());
    for (i, want) in want.iter().enumerate() {
        let entry = &table[4 + i * 8..][..8];
        let start = u32::from_le_bytes(entry[..4].try_into().unwrap()) as usize;
        let end = u32::from_le_bytes(entry[4..].try_into().unwrap()) as usize;
        assert_eq!(&data[start..end], *want, "file {i}");
    }
}

#[test]
fn other_signatures_and_missing_sections_are_errors() {
    assert!(NitroFile::parse(NARC, b"NCLR").is_err());
    let file = NitroFile::parse(NARC, b"NARC").unwrap();
    assert!(file.find(b"NOPE").unwrap().is_none());
    assert!(file.require(b"NOPE").is_err());
}

/// Whatever the result is, sections stay inside the file and are as many as the header says.
fn walk(data: &[u8]) {
    let Ok(file) = NitroFile::parse(data, b"NARC") else {
        return;
    };
    let mut seen = 0;
    for section in file.sections() {
        seen += 1;
        if let Ok(section) = section {
            assert!(section.data.len() < data.len());
        }
    }
    assert!(seen <= usize::from(u16::from_le_bytes([data[14], data[15]])));
    for tag in [b"BTAF", b"BTNF", b"GMIF", b"NOPE"] {
        let _ = file.find(tag);
    }
    let _ = payload(&data, 0, u64::MAX);
    let _ = payload(&data, u64::MAX, 1);
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for i in 0..NARC.len() {
        for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, NARC[i] ^ 0x55] {
            let mut damaged = NARC.to_vec();
            damaged[i] = value;
            walk(&damaged);
        }
    }
    for len in 0..=NARC.len() {
        walk(&NARC[..len]);
    }
}

#[test]
fn huge_counts_and_sizes_give_errors() {
    // 65535 sections promised, one present: the list ends with an error, it does not run on.
    let mut file = NARC[..0x20].to_vec();
    file[14..16].copy_from_slice(&0xFFFFu16.to_le_bytes());
    let file = NitroFile::parse(&file[..], b"NARC").unwrap();
    assert!(file.sections().count() <= 2);
    // A section size smaller than its own header, and one of 4 GiB.
    for size in [0u32, 7, u32::MAX] {
        let mut bad = NARC.to_vec();
        bad[0x14..0x18].copy_from_slice(&size.to_le_bytes());
        let file = NitroFile::parse(&bad[..], b"NARC").unwrap();
        assert!(file.sections().next().unwrap().is_err());
    }
}
