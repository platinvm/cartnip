//! `files*.garc` are written by our own fixture script, and `packed*.garc` by pk3DS's packer
//! (`GARC.PackGARC`). pk3DS's reader (`GARC.UnpackGARC`, C#) read each of them, and wrote `*.dump`:
//! the version, and for every entry its slots and where each file is, how long, and its bytes. Those
//! dumps are compared here. The packed ones have a folder whose files are stored out of order.
//! Not compared with anything independent: version 4 and 6 header fields we do not read (sizes,
//! padding) and entries of more than one file as `Garc::file` returns them (the first slot).
//! Not tried on real files by this test.

use cartnip_garc::GarcExt;
use std::fmt::Write;

const FILES: [(&str, &[u8], &str); 6] = [
    (
        "files4",
        include_bytes!("../../../../testdata/files4.garc"),
        include_str!("../../../../testdata/files4.garc.dump"),
    ),
    (
        "files6",
        include_bytes!("../../../../testdata/files6.garc"),
        include_str!("../../../../testdata/files6.garc.dump"),
    ),
    (
        "files6_pad",
        include_bytes!("../../../../testdata/files6_pad.garc"),
        include_str!("../../../../testdata/files6_pad.garc.dump"),
    ),
    (
        "files_none",
        include_bytes!("../../../../testdata/files_none.garc"),
        include_str!("../../../../testdata/files_none.garc.dump"),
    ),
    (
        "packed4",
        include_bytes!("../../../../testdata/packed4.garc"),
        include_str!("../../../../testdata/packed4.garc.dump"),
    ),
    (
        "packed6",
        include_bytes!("../../../../testdata/packed6.garc"),
        include_str!("../../../../testdata/packed6.garc.dump"),
    ),
];

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// Writes a file the way `tools/Pk3dsRef` does. The offset is that of the slice in the archive.
fn dump(data: &[u8]) -> String {
    let garc = data.as_garc().unwrap();
    let mut out = format!("garc version {:x} entries {}\n", garc.version(), garc.len());
    for i in 0..garc.len() {
        let entry = garc.entry(i).unwrap();
        writeln!(out, "entry {i} vector {:08x}", entry.slots()).unwrap();
        for file in entry.files() {
            let (slot, bytes) = file.unwrap();
            let offset = bytes.as_ptr() as usize - data.as_ptr() as usize;
            writeln!(
                out,
                " file {slot} offset {offset} length {} data {}",
                bytes.len(),
                hex(bytes)
            )
            .unwrap();
        }
    }
    out
}

#[test]
fn entries_and_files_like_pk3ds() {
    for (name, file, want) in FILES {
        assert_eq!(dump(file), want, "{name}");
    }
}

#[test]
fn the_first_file_of_an_entry() {
    let data = FILES[0].1;
    let garc = data.as_garc().unwrap();
    assert_eq!(garc.file(0).unwrap(), b"one");
    // Slots 0 and 2.
    assert_eq!(garc.file(1).unwrap(), b"two");
    // Nothing in it.
    assert!(garc.file(2).is_err());
    assert_eq!(garc.file(3).unwrap(), b"");
    // Only slot 5 and 31.
    assert_eq!(garc.file(4).unwrap().len(), 10);
    assert_eq!(garc.files().len(), garc.len());
    assert!(garc.file(garc.len()).is_err());
    assert!(garc.file(usize::MAX).is_err());
    let entry = garc.entry(1).unwrap();
    assert_eq!(entry.get(1).unwrap(), None);
    assert_eq!(entry.get(32).unwrap(), None);
    assert_eq!(entry.get(u32::MAX).unwrap(), None);
}

#[test]
fn other_files_are_rejected() {
    assert!(include_bytes!("../../../../testdata/sprite4.ncgr")
        .as_garc()
        .is_err());
    assert!(FILES[0].1[..0x20].as_garc().is_err());
    let mut file = FILES[0].1.to_vec();
    file[10] = 5; // version 0x0500
    assert!(file.as_garc().is_err());
    // A file cut in the middle of its data is still an archive, but not a whole one.
    let cut = &FILES[0].1[..FILES[0].1.len() - 100];
    let garc = cut.as_garc().unwrap();
    assert!(garc.files().any(|f| f.is_err()));
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    if let Ok(garc) = data.as_garc() {
        assert!(!garc.is_empty() || garc.entry(0).is_err());
        // Four bytes of the offset table for each entry.
        assert!(garc.len() * 4 <= data.len());
        for i in 0..garc.len().min(1000) {
            if let Ok(entry) = garc.entry(i) {
                let _ = garc.file(i);
                for file in entry.files().flatten() {
                    assert!(file.1.len() <= data.len());
                }
            }
        }
        let _ = garc.entry(usize::MAX);
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for (_, file, _) in FILES {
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
