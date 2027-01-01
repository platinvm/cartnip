//! `tree.fnt` and `test.nds` were written by ndspy 4.2.0, see `tools/make_fixtures.py`, which
//! also makes ndspy read them back. What ndspy says is in the text files next to them: every
//! path with its file id, and the files of the ROM. The ROM's tables are cut out with the
//! offsets of its header (0x40 and 0x48). Not tried on real files.

use cartnip_nitrofs::{NameTable, Ranges, Target};

const TREE: &[u8] = include_bytes!("../../../../testdata/tree.fnt");
const TREE_PATHS: &str = include_str!("../../../../testdata/tree.paths");
const ROM: &[u8] = include_bytes!("../../../../testdata/test.nds");
const ROM_PATHS: &str = include_str!("../../../../testdata/test.paths");
const ROM_FILES: &[u8] = include_bytes!("../../../../testdata/test.files");

fn paths(text: &str) -> Vec<(String, u16)> {
    text.lines()
        .map(|line| {
            let (id, path) = line.split_once(' ').unwrap();
            (path.to_string(), id.parse().unwrap())
        })
        .collect()
}

fn lengths(mut rest: &[u8]) -> Vec<&[u8]> {
    let mut files = vec![];
    while !rest.is_empty() {
        let len = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
        files.push(&rest[4..4 + len]);
        rest = &rest[4 + len..];
    }
    files
}

fn word(at: usize) -> usize {
    u32::from_le_bytes(ROM[at..at + 4].try_into().unwrap()) as usize
}

fn rom_tables() -> (&'static [u8], &'static [u8]) {
    let fnt = &ROM[word(0x40)..][..word(0x44)];
    let fat = &ROM[word(0x48)..][..word(0x4C)];
    (fnt, fat)
}

#[test]
fn tree_like_ndspy() {
    let names = NameTable::new(TREE).unwrap();
    let want = paths(TREE_PATHS);
    assert_eq!(names.files().unwrap(), want);
    for (path, id) in &want {
        assert_eq!(names.find(path).unwrap(), Some(Target::File(*id)), "{path}");
        assert_eq!(
            names.find(&format!("/{path}")).unwrap(),
            Some(Target::File(*id))
        );
    }
}

#[test]
fn directories_and_misses() {
    let names = NameTable::new(TREE).unwrap();
    assert_eq!(
        names.find("").unwrap(),
        Some(Target::Dir(NameTable::<&[u8]>::ROOT))
    );
    let Some(Target::Dir(deep)) = names.find("deep").unwrap() else {
        panic!("deep is a directory")
    };
    let listed: Vec<_> = names
        .entries(deep)
        .unwrap()
        .map(|e| e.unwrap().name.to_str().unwrap().to_string())
        .collect();
    assert_eq!(listed, ["x", "leaf"]);
    let Some(Target::Dir(empty)) = names.find("empty").unwrap() else {
        panic!("empty is a directory")
    };
    assert_eq!(names.entries(empty).unwrap().count(), 0);
    for miss in ["nope", "deep/nope", "a.bin/x", "A.BIN", "deep/leaf/y.txt/z"] {
        assert_eq!(names.find(miss).unwrap(), None, "{miss}");
    }
    assert!(names.entries(0).is_err());
    assert!(names.entries(0xF000 + 5).is_err());
    assert!(names.entries(u16::MAX).is_err());
}

#[test]
fn rom_names_like_ndspy() {
    let (fnt, _) = rom_tables();
    let names = NameTable::new(fnt).unwrap();
    assert_eq!(names.files().unwrap(), paths(ROM_PATHS));
}

#[test]
fn rom_files_like_ndspy() {
    let (_, fat) = rom_tables();
    let table = Ranges::new(fat);
    let want = lengths(ROM_FILES);
    assert_eq!(table.len(), want.len());
    assert!(!table.is_empty());
    for (i, want) in want.iter().enumerate() {
        assert_eq!(table.get(i, &ROM).unwrap(), *want, "file {i}");
    }
    assert!(table.get(want.len(), &ROM).is_err());
    assert!(table.get(usize::MAX, &ROM).is_err());
    assert!(Ranges::new(&fat[..fat.len() - 1])
        .get(want.len() - 1, &ROM)
        .is_err());
}

#[test]
fn ranges_that_leave_the_data() {
    let mut fat = [0u8; 16];
    fat[..8].copy_from_slice(&[4, 0, 0, 0, 2, 0, 0, 0]); // ends before it starts
    fat[8..].copy_from_slice(&[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]); // far past the end
    let table = Ranges::new(&fat[..]);
    let data = &[0u8; 64][..];
    assert!(table.get(0, &data).is_err());
    assert!(table.get(1, &data).is_err());
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_names(data: &[u8]) {
    if let Ok(names) = NameTable::new(data) {
        if let Ok(files) = names.files() {
            assert!(files.len() <= 0x1_0000);
        }
        for dir in (0xF000..=0xF010).chain([0, 0xFFFF]) {
            if let Ok(entries) = names.entries(dir) {
                // Each entry takes at least two bytes, so a listing cannot outgrow its file.
                assert!(entries.count() <= data.len() / 2 + 1);
            }
        }
        let _ = names.find("deep/leaf/z");
        let _ = names.find("many/f9");
    }
}

fn use_ranges(table: &[u8], data: &[u8]) {
    let ranges = Ranges::new(table);
    assert_eq!(ranges.len(), table.len() / 8);
    for i in (0..ranges.len() + 2).chain([usize::MAX]) {
        if let Ok(file) = ranges.get(i, &data) {
            assert!(file.len() <= data.len());
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    let (fnt, fat) = rom_tables();
    let mut tables = vec![TREE, fnt];
    tables.dedup();
    for table in tables {
        for i in 0..table.len() {
            for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, table[i] ^ 0x55] {
                let mut damaged = table.to_vec();
                damaged[i] = value;
                use_names(&damaged);
            }
        }
        for len in 0..=table.len() {
            use_names(&table[..len]);
        }
    }
    for i in 0..fat.len() {
        for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, fat[i] ^ 0x55] {
            let mut damaged = fat.to_vec();
            damaged[i] = value;
            use_ranges(&damaged, ROM);
        }
    }
    for len in 0..=fat.len() {
        use_ranges(&fat[..len], ROM);
    }
    for len in (0..=ROM.len()).step_by(97) {
        use_ranges(fat, &ROM[..len]);
    }
}

/// A chain of 1000 directories with 127-byte names, and many files in the last one. Listing
/// every path would take gigabytes, so it has to stop with an error.
#[test]
fn a_deep_tree_does_not_fill_memory() {
    assert_eq!(chain(1).files().unwrap().len(), 1);
    assert!(chain(60_000).files().is_err());
}

fn chain(files: usize) -> NameTable<&'static [u8]> {
    const DIRS: usize = 1000;
    let name = [b'd'; 127];
    let mut heads = vec![];
    let mut body = vec![];
    let base = 8 * DIRS;
    for dir in 0..DIRS {
        heads.extend(((base + body.len()) as u32).to_le_bytes());
        heads.extend(0u16.to_le_bytes());
        heads.extend(
            if dir == 0 {
                DIRS as u16
            } else {
                0xF000 + dir as u16 - 1
            }
            .to_le_bytes(),
        );
        if dir + 1 < DIRS {
            body.push(0x80 | 127);
            body.extend(name);
            body.extend((0xF000 + dir as u16 + 1).to_le_bytes());
        } else {
            for _ in 0..files {
                body.extend([1, b'f']);
            }
        }
        body.push(0);
    }
    let table = [heads, body].concat();
    NameTable::new(&*Box::leak(table.into_boxed_slice())).unwrap()
}
