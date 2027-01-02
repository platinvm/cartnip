//! `test.romfs` (wrapped in IVFC) and `bare.romfs` (level 3 alone) are synthetic, written by
//! `tools/make_fixtures.py`. pyctr 0.7.6 read them back there and wrote every path, with the place
//! and size of every file, to `*.files`.

use cartnip_core::{Confidence, Probe};
use cartnip_ctr_romfs::{CtrRomfs, CtrRomfsExt, Dir};

const WRAPPED: &[u8] = include_bytes!("../../../../testdata/test.romfs");
const BARE: &[u8] = include_bytes!("../../../../testdata/bare.romfs");
const WRAPPED_FILES: &str = include_str!("../../../../testdata/test.romfs.files");
const BARE_FILES: &str = include_str!("../../../../testdata/bare.romfs.files");

/// Lines in the form of `*.files` for everything under `dir`.
fn walk(whole: &[u8], romfs: &CtrRomfs<&[u8]>, dir: Dir, path: &str, out: &mut Vec<String>) {
    out.push(format!("dir\t{}", if path.is_empty() { "/" } else { path }));
    for file in romfs.files(dir).unwrap() {
        let path = format!("{path}/{}", romfs.file_name(file).unwrap());
        let data = romfs.data(file).unwrap();
        assert_eq!(data.len() as u64, file.size());
        assert_eq!(romfs.file(&path).unwrap(), Some(data));
        // pyctr gives empty files the place they claim, which is inside the file here.
        let at = data.as_ptr() as usize - whole.as_ptr() as usize;
        let at = if data.is_empty() { 0 } else { at };
        out.push(format!("file\t{path}\t{at}\t{}", data.len()));
    }
    for child in romfs.dirs(dir).unwrap() {
        let path = format!("{path}/{}", romfs.dir_name(child).unwrap());
        walk(whole, romfs, child, &path, out);
    }
}

fn compare(file: &[u8], expected: &str) {
    let romfs = file.as_ctr_romfs().unwrap();
    assert_eq!(romfs.dir_name(romfs.root()).unwrap(), "");
    let mut found = Vec::new();
    walk(file, &romfs, romfs.root(), "", &mut found);
    let mut expected: Vec<String> = expected
        .lines()
        .map(|line| match line.strip_suffix("\t0") {
            Some(empty) => format!("{}\t0\t0", empty.rsplit_once('\t').unwrap().0),
            None => line.to_string(),
        })
        .collect();
    found.sort();
    expected.sort();
    assert_eq!(found, expected);
}

#[test]
fn wrapped_like_pyctr() {
    compare(WRAPPED, WRAPPED_FILES);
}

#[test]
fn bare_like_pyctr() {
    compare(BARE, BARE_FILES);
}

#[test]
fn lists_keep_the_stored_order() {
    let romfs = WRAPPED.as_ctr_romfs().unwrap();
    let names: Vec<_> = romfs
        .files(romfs.root())
        .unwrap()
        .into_iter()
        .map(|f| romfs.file_name(f).unwrap())
        .collect();
    assert_eq!(names, ["zz.txt", "empty", "héllo wörld.bin", "a.txt"]);
}

#[test]
fn lookups_by_path() {
    let romfs = WRAPPED.as_ctr_romfs().unwrap();
    assert_eq!(romfs.file("sub//deeper/z").unwrap(), Some(b"z".as_slice()));
    for missing in ["", "/", "/sub", "/A.txt", "/a.txt/x", "/nope/z", "/sub/z"] {
        assert_eq!(romfs.file(missing).unwrap(), None, "{missing}");
    }
}

#[test]
fn probes() {
    assert_eq!(CtrRomfs::probe(&WRAPPED), Confidence::Certain);
    assert_eq!(CtrRomfs::probe(&BARE), Confidence::Likely);
    assert_eq!(CtrRomfs::probe(&&WRAPPED[..0x100]), Confidence::Likely); // magic, but cut
    assert_eq!(CtrRomfs::probe(&&b"SARC"[..]), Confidence::No);
}

/// Where the directory and file tables of `bare.romfs` start.
fn tables() -> (usize, usize) {
    let word = |at: usize| u32::from_le_bytes(BARE[at..at + 4].try_into().unwrap()) as usize;
    (word(0x0C), word(0x1C))
}

#[test]
fn loops_are_errors() {
    let (dirs, files) = tables();
    let set = |at: usize, value: u32| {
        let mut file = BARE.to_vec();
        file[at..at + 4].copy_from_slice(&value.to_le_bytes());
        file
    };
    // The first file of the root is its own sibling.
    let looped = set(files + 4, 0);
    let romfs = looped.as_slice().as_ctr_romfs().unwrap();
    assert!(romfs.files(romfs.root()).is_err());
    // The root is its own child.
    let looped = set(dirs + 8, 0);
    let romfs = looped.as_slice().as_ctr_romfs().unwrap();
    assert!(romfs.dirs(romfs.root()).is_err());
    assert!(romfs.file("/sub/y").is_err());
}

/// Reads everything under `dir`. The tree cannot be larger than the file that holds it.
fn use_dir(data: &[u8], romfs: &CtrRomfs<&[u8]>, dir: Dir, left: &mut usize) {
    *left = left.checked_sub(1).expect("more entries than bytes");
    let _ = romfs.dir_name(dir);
    for file in romfs.files(dir).unwrap_or_default() {
        let _ = romfs.file_name(file);
        if let Ok(part) = romfs.data(file) {
            assert!(part.len() <= data.len());
        }
    }
    for child in romfs.dirs(dir).unwrap_or_default() {
        use_dir(data, romfs, child, left);
    }
}

fn use_it(data: &[u8]) {
    let _ = CtrRomfs::probe(&data);
    let Ok(romfs) = data.as_ctr_romfs() else {
        return;
    };
    use_dir(data, &romfs, romfs.root(), &mut data.len());
    let _ = romfs.file("/sub/deeper/z");
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for file in [WRAPPED, BARE] {
        let wrapped = file.starts_with(b"IVFC");
        // Between the IVFC header and level 3 nothing is read.
        for i in (0..file.len()).filter(|&i| !wrapped || !(0x60..0x1000).contains(&i)) {
            for value in [0x00, 0x01, 0x18, 0x7F, 0x80, 0xFF, file[i] ^ 0x55] {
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
