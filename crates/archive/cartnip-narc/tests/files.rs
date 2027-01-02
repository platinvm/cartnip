//! `named.narc` and `nitro.narc` were written by ndspy 4.2.0, see `tools/make_fixtures.py`, which
//! also makes ndspy read them back. What ndspy found is in `named.files` and `nitro.files` (each
//! file after its length) and `named.paths` (`id path` per line). `nitro.narc` has names that
//! are only `a` to `d`; `named.narc` has a directory and an empty file. Not tried on real files.

use cartnip_narc::{NarcExt, Target};

const NAMED: &[u8] = include_bytes!("../../../../testdata/named.narc");
const NAMED_FILES: &[u8] = include_bytes!("../../../../testdata/named.files");
const NAMED_PATHS: &str = include_str!("../../../../testdata/named.paths");
const FLAT: &[u8] = include_bytes!("../../../../testdata/nitro.narc");
const FLAT_FILES: &[u8] = include_bytes!("../../../../testdata/nitro.files");

fn lengths(mut rest: &[u8]) -> Vec<&[u8]> {
    let mut files = vec![];
    while !rest.is_empty() {
        let len = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
        files.push(&rest[4..4 + len]);
        rest = &rest[4 + len..];
    }
    files
}

#[test]
fn files_like_ndspy() {
    for (archive, want) in [(NAMED, NAMED_FILES), (FLAT, FLAT_FILES)] {
        let narc = archive.as_narc().unwrap();
        let want = lengths(want);
        assert_eq!(narc.len(), want.len());
        assert!(!narc.is_empty());
        assert_eq!(narc.files().len(), want.len());
        for (i, want) in want.iter().enumerate() {
            let file = narc.file(i).unwrap();
            assert_eq!(file, *want, "file {i}");
            // Borrowed from the archive, not copied.
            if !want.is_empty() {
                let at = file.as_ptr() as usize - archive.as_ptr() as usize;
                assert!(at + file.len() <= archive.len());
            }
        }
        assert!(narc.file(want.len()).is_err());
        assert!(narc.file(usize::MAX).is_err());
        assert_eq!(narc.files().filter(|f| f.is_err()).count(), 0);
    }
}

#[test]
fn names_like_ndspy() {
    let narc = NAMED.as_narc().unwrap();
    let want: Vec<(String, u16)> = NAMED_PATHS
        .lines()
        .map(|line| {
            let (id, path) = line.split_once(' ').unwrap();
            (path.to_string(), id.parse().unwrap())
        })
        .collect();
    let names = narc.names().unwrap();
    assert_eq!(names.files().unwrap(), want);
    assert_eq!(names.find("sub/text.txt").unwrap(), Some(Target::File(2)));
    // A file found by name is the file ndspy has under that id.
    let files = lengths(NAMED_FILES);
    let Some(Target::File(id)) = names.find("sub/last").unwrap() else {
        panic!("a file")
    };
    assert_eq!(narc.file(id.into()).unwrap(), files[4]);

    let flat = FLAT.as_narc().unwrap().names().unwrap().files().unwrap();
    assert_eq!(flat.len(), 4);
    assert_eq!(flat[3], ("d".to_string(), 3));
}

#[test]
fn other_files_are_rejected() {
    assert!(include_bytes!("../../../../testdata/sprite4.nclr")
        .as_narc()
        .is_err());
    assert!(NAMED[..0x10].as_narc().is_err());
    assert!(b"".as_narc().is_err());
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    if let Ok(narc) = data.as_narc() {
        assert!(narc.len() <= data.len());
        for file in narc.files().flatten() {
            assert!(file.len() <= data.len());
        }
        let _ = narc.file(usize::MAX);
        if let Ok(names) = narc.names() {
            if let Ok(files) = names.files() {
                assert!(files.len() <= 0x1_0000);
            }
            let _ = names.find("sub/text.txt");
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for file in [NAMED, FLAT] {
        for i in 0..file.len() {
            for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, file[i] ^ 0x55] {
                let mut damaged = file.to_vec();
                damaged[i] = value;
                use_it(&damaged);
            }
        }
        for len in 0..=file.len() {
            use_it(&file[..len]);
        }
    }
}

/// A NARC that is cut inside its last section is cut, not smaller: it must not parse, and it is
/// not recognised as certain.
#[test]
fn a_cut_archive_is_an_error_and_not_certain() {
    use cartnip_core::{Confidence, Probe};
    for whole in [NAMED, FLAT] {
        for cut in 1..=16 {
            let short = &whole[..whole.len() - cut];
            assert!(short.as_narc().is_err(), "cut {cut}");
            assert_ne!(cartnip_narc::Narc::probe(&short), Confidence::Certain);
        }
    }
}
