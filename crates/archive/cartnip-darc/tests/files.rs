//! The archives are written by our own fixture script, which also lists the path and bytes of
//! every file it put in (`*.files`, as for SARC). pk3DS's own reader (`DARC`, C#) read each of
//! them and wrote `*.dump`: the name of every entry, where each directory ends, and where each file
//! is, how long, and its bytes. Those dumps are compared here entry by entry; the paths of
//! `Darc::files` are compared with what went in. The file table of every archive is laid out by our
//! script (3dbrew describes the format but no tool writes it), so the dumps agree on how the
//! fields are read, not on whether our script lays out the archives as the games do.
//! Not tried on real files by this test.

use cartnip_darc::DarcExt;
use std::fmt::Write;

const FILES: [(&str, &[u8], &[u8], &str); 4] = [
    (
        "tree",
        include_bytes!("../../../../testdata/tree.darc"),
        include_bytes!("../../../../testdata/tree.darc.files"),
        include_str!("../../../../testdata/tree.darc.dump"),
    ),
    (
        "tree_aligned",
        include_bytes!("../../../../testdata/tree_aligned.darc"),
        include_bytes!("../../../../testdata/tree_aligned.darc.files"),
        include_str!("../../../../testdata/tree_aligned.darc.dump"),
    ),
    (
        "flat",
        include_bytes!("../../../../testdata/flat.darc"),
        include_bytes!("../../../../testdata/flat.darc.files"),
        include_str!("../../../../testdata/flat.darc.dump"),
    ),
    (
        "empty",
        include_bytes!("../../../../testdata/empty.darc"),
        include_bytes!("../../../../testdata/empty.darc.files"),
        include_str!("../../../../testdata/empty.darc.dump"),
    ),
];

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// Writes a file the way `tools/Pk3dsRef` does. The offset is that of the slice in the archive.
fn dump(data: &[u8]) -> String {
    let darc = data.as_darc().unwrap();
    let mut out = format!("darc entries {}\n", darc.len());
    for i in 0..darc.len() {
        let entry = darc.entry(i).unwrap();
        let name = darc.name(&entry).unwrap();
        if let Some(end) = entry.dir_end() {
            writeln!(out, "dir {i} name {name} end {end}").unwrap();
        } else {
            let bytes = darc.data(&entry).unwrap();
            let offset = bytes.as_ptr() as usize - data.as_ptr() as usize;
            writeln!(
                out,
                "file {i} name {name} offset {offset} length {} data {}",
                bytes.len(),
                hex(bytes)
            )
            .unwrap();
        }
    }
    out
}

/// One length-prefixed part, and what follows it.
fn take(rest: &[u8]) -> (&[u8], &[u8]) {
    let len = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
    (&rest[4..4 + len], &rest[4 + len..])
}

#[test]
fn entries_like_pk3ds() {
    for (name, file, _, want) in FILES {
        assert_eq!(dump(file), want, "{name}");
    }
}

#[test]
fn paths_and_files_as_written() {
    for (name, file, listing, _) in FILES {
        let mut rest = listing;
        let mut want = vec![];
        while !rest.is_empty() {
            let (path, after) = take(rest);
            let (data, after) = take(after);
            want.push((std::str::from_utf8(path).unwrap().to_string(), data));
            rest = after;
        }
        assert_eq!(file.as_darc().unwrap().files().unwrap(), want, "{name}");
    }
}

#[test]
fn the_entries_are_bounded() {
    let darc = FILES[0].1.as_darc().unwrap();
    assert!(darc.entry(darc.len()).is_err());
    assert!(darc.entry(usize::MAX).is_err());
    let root = darc.entry(0).unwrap();
    assert!(root.is_dir() && darc.data(&root).is_err());
    assert_eq!(root.dir_end(), Some(darc.len() as u32));
    assert!(!FILES[3].1.as_darc().unwrap().is_empty());
}

#[test]
fn other_files_are_rejected() {
    assert!(include_bytes!("../../../../testdata/sprite4.ncgr")
        .as_darc()
        .is_err());
    assert!(FILES[0].1[..0x20].as_darc().is_err());
    let mut big = FILES[0].1.to_vec();
    big[4..6].copy_from_slice(&[0xFE, 0xFF]); // the other byte order
    assert!(big.as_darc().is_err());
    // More entries than the table holds.
    let mut many = FILES[0].1.to_vec();
    many[0x1C + 8..0x1C + 12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(many.as_darc().is_err());
}

#[test]
fn directories_that_nest_wrongly_are_errors() {
    // The directory "sub" (entry 3) ends past its parent.
    let mut file = FILES[0].1.to_vec();
    file[0x1C + 3 * 12 + 8..0x1C + 3 * 12 + 12].copy_from_slice(&1000u32.to_le_bytes());
    assert!(file.as_darc().unwrap().files().is_err());
    // A directory that ends at itself: nothing inside, and it must not loop.
    let mut file = FILES[0].1.to_vec();
    file[0x1C + 3 * 12 + 8..0x1C + 3 * 12 + 12].copy_from_slice(&3u32.to_le_bytes());
    let _ = file.as_darc().unwrap().files();
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    if let Ok(darc) = data.as_darc() {
        // Twelve bytes of the table for each entry.
        assert!(darc.len() * 12 <= data.len());
        for i in 0..darc.len().min(1000) {
            if let Ok(entry) = darc.entry(i) {
                let _ = darc.name(&entry);
                if let Ok(bytes) = darc.data(&entry) {
                    assert!(bytes.len() <= data.len());
                }
            }
        }
        if let Ok(files) = darc.files() {
            assert!(files.len() <= darc.len());
            for (path, bytes) in files {
                assert!(bytes.len() <= data.len());
                assert!(path.len() <= 64 << 20);
            }
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for (_, file, _, _) in FILES {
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
