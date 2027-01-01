//! Every archive was written by oead 1.3.0 (Nintendo's SARC code), see `tools/make_fixtures.py`, and
//! read back by it. `*.files` holds what oead found, in archive order: each path and file after
//! its length. `layout` and `layout.be` are little and big endian; `layout.aligned` pads its files
//! to 0x80; `clash` has two paths with one hash. Not tried on real files.

use cartnip_sarc::SarcExt;

const ARCHIVES: [(&[u8], &[u8]); 4] = [
    (
        include_bytes!("../../../../testdata/layout.sarc"),
        include_bytes!("../../../../testdata/layout.files"),
    ),
    (
        include_bytes!("../../../../testdata/layout.be.sarc"),
        include_bytes!("../../../../testdata/layout.be.files"),
    ),
    (
        include_bytes!("../../../../testdata/layout.aligned.sarc"),
        include_bytes!("../../../../testdata/layout.aligned.files"),
    ),
    (
        include_bytes!("../../../../testdata/clash.sarc"),
        include_bytes!("../../../../testdata/clash.files"),
    ),
];

/// One length-prefixed part, and what follows it.
fn take(rest: &[u8]) -> (&[u8], &[u8]) {
    let len = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
    (&rest[4..4 + len], &rest[4 + len..])
}

/// `(path, file)` for each file, as oead listed them.
fn expected(mut rest: &[u8]) -> Vec<(&str, &[u8])> {
    let mut files = vec![];
    while !rest.is_empty() {
        let (path, after) = take(rest);
        let (data, after) = take(after);
        files.push((std::str::from_utf8(path).unwrap(), data));
        rest = after;
    }
    files
}

#[test]
fn files_like_oead() {
    for (archive, listing) in ARCHIVES {
        let sarc = archive.as_sarc().unwrap();
        let want = expected(listing);
        assert_eq!(sarc.len(), want.len());
        assert!(!sarc.is_empty());
        let mut last = 0;
        for (i, (path, data)) in want.iter().enumerate() {
            // oead lists files by hash, like the archive does.
            let node = sarc.node(i).unwrap();
            assert!(node.hash >= last);
            last = node.hash;
            assert_eq!(node.hash, sarc.hash(path), "{path}");
            assert_eq!(sarc.name(&node).unwrap().unwrap(), path.as_bytes());
            assert_eq!(sarc.data(&node).unwrap(), *data, "{path}");
            // Found by path too. Paths with one hash are told apart by name.
            assert_eq!(sarc.file(path).unwrap(), Some(*data), "{path}");
        }
        assert!(sarc.node(want.len()).is_err());
        assert_eq!(sarc.file("missing").unwrap(), None);
        assert_eq!(sarc.file("").unwrap(), None);
    }
}

#[test]
fn files_are_borrowed_from_the_archive() {
    let (archive, _) = ARCHIVES[0];
    let file = archive.as_sarc().unwrap().file("bin").unwrap().unwrap();
    let at = file.as_ptr() as usize - archive.as_ptr() as usize;
    assert!(at + file.len() <= archive.len());
    assert_eq!(file.len(), 66);
}

#[test]
fn clashing_paths_have_one_hash() {
    let (archive, _) = ARCHIVES[3];
    let sarc = archive.as_sarc().unwrap();
    assert_eq!(sarc.node(0).unwrap().hash, sarc.node(1).unwrap().hash);
    assert_eq!(sarc.file("pvcrdcm").unwrap(), Some(&b"first"[..]));
    assert_eq!(sarc.file("aybooqd").unwrap(), Some(&b"second"[..]));
}

#[test]
fn other_files_are_rejected() {
    let (archive, _) = ARCHIVES[0];
    assert!(include_bytes!("../../../../testdata/sprite4.nclr")
        .as_sarc()
        .is_err());
    assert!(archive[..0x14].as_sarc().is_err());
    assert!(b"".as_sarc().is_err());
    let mut bad_order = archive.to_vec();
    bad_order[6..8].copy_from_slice(&[0, 0]);
    assert!(bad_order.as_sarc().is_err());
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    let Ok(sarc) = data.as_sarc() else { return };
    assert!(sarc.len() <= data.len());
    for i in 0..sarc.len() {
        let Ok(node) = sarc.node(i) else { continue };
        if let Ok(Some(name)) = sarc.name(&node) {
            assert!(name.len() <= 0x1000);
        }
        if let Ok(file) = sarc.data(&node) {
            assert!(file.len() <= data.len());
        }
    }
    let _ = sarc.file("bin");
    let _ = sarc.file("n3");
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for (file, _) in ARCHIVES {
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
