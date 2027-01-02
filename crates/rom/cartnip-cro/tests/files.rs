//! The modules `module.cro` and `minimal.cro` are written by our own fixture script, because no tool
//! writes CRO files. What they mean is read by the loader for IDA that wwylele wrote (`cro.py`), which
//! `tools/dump_cro.py` runs with a stub for IDA: it wrote the `*.ref` files, which say what it would
//! put in the database (the segments, every internal patch as address and value, every import batch
//! with its symbol, the exports). Those are compared here, line by line. Not compared with anything
//! independent: the export tree, the static patches and static anonymous symbols (only bounds), the hashes,
//! and the patch kinds other than 2 and 3. Not tried on real files by this test.

use cartnip_core::Error;
use cartnip_cro::{CroExt, Import, SegmentKind, Tag, ABSOLUTE};
use std::fmt::Write;

const FILES: [(&str, &[u8], &str); 2] = [
    (
        "module",
        include_bytes!("../../../../testdata/module.cro"),
        include_str!("../../../../testdata/module.cro.ref"),
    ),
    (
        "minimal",
        include_bytes!("../../../../testdata/minimal.cro"),
        include_str!("../../../../testdata/minimal.cro.ref"),
    ),
];

/// Writes a file the way `tools/dump_cro.py` does: what the loader for IDA would put in its database,
/// with the addresses it makes up (the module loaded at 0x100000, the zeroed data at 0x8000000).
fn dump(data: &[u8]) -> Result<String, cartnip_core::Error> {
    const BASE: u64 = 0x10_0000;
    let cro = data.as_cro()?;
    let mut out = String::from("seg header 0x0 0x80 RODATA\n");
    let tables = u64::from(cro.segment_table());
    writeln!(
        out,
        "seg tables {tables:#x} {:#x} RODATA",
        u64::from(cro.data().0) - tables
    )
    .unwrap();
    let mut address = Vec::new();
    for i in 0..cro.segment_count() {
        let s = cro.segment(i)?;
        let at = if s.kind == SegmentKind::Bss {
            0x800_0000
        } else {
            u64::from(s.offset)
        };
        address.push(at);
        let (name, kind) = match s.kind {
            SegmentKind::Text => (".text", "CODE"),
            SegmentKind::Rodata => (".rodata", "DATA"),
            SegmentKind::Data => (".data", "DATA"),
            SegmentKind::Bss => (".bss", "BSS"),
            _ => unreachable!(),
        };
        if s.size != 0 {
            writeln!(out, "seg {name} {at:#x} {:#x} {kind}", s.size).unwrap();
        }
    }
    let place = |tag: Tag| -> u64 { address[tag.segment() as usize] + u64::from(tag.offset()) };
    for i in 0..cro.internal_patch_count() {
        let p = cro.internal_patch(i)?;
        let target = place(p.target);
        let source = BASE + address[p.source as usize] + u64::from(p.shift);
        let value = if p.kind == ABSOLUTE {
            source
        } else {
            source.wrapping_sub(BASE + target)
        };
        writeln!(out, "patch {target:#x} {:#x}", value & 0xFFFF_FFFF).unwrap();
    }
    let batch =
        |out: &mut String, import: Import, name: String| -> Result<(), cartnip_core::Error> {
            for patch in cro.batch(import.batch) {
                writeln!(out, "name {:#x} _import_{name}", place(patch?.target)).unwrap();
            }
            Ok(())
        };
    for i in 0..cro.named_import_count() {
        let (name, import) = cro.named_import(i)?;
        batch(&mut out, import, String::from_utf8_lossy(name).into_owned())?;
    }
    for i in 0..cro.module_count() {
        let module = cro.module(i)?;
        let name = String::from_utf8_lossy(module.name).into_owned();
        for import in cro.indexed_imports(&module) {
            let import = import?;
            batch(&mut out, import, format!("{name}_{}", import.key))?;
        }
        for import in cro.anonymous_imports(&module) {
            let import = import?;
            batch(&mut out, import, format!("{name}_{:08X}", import.key))?;
        }
    }
    let entry = |tag: Tag| -> u64 {
        let at = place(tag);
        let code = cro
            .segment(tag.segment().into())
            .map(|s| s.kind == SegmentKind::Text)
            .unwrap_or(false);
        if code {
            at & !1
        } else {
            at
        }
    };
    for i in 0..cro.named_export_count() {
        let e = cro.named_export(i)?;
        writeln!(
            out,
            "entry {} {:#x}",
            String::from_utf8_lossy(e.name),
            entry(e.target)
        )
        .unwrap();
    }
    for i in 0..cro.indexed_export_count() {
        writeln!(
            out,
            "entry indexedExport_{i} {:#x}",
            entry(cro.indexed_export(i)?)
        )
        .unwrap();
    }
    Ok(out)
}

#[test]
fn segments_patches_imports_and_exports_like_the_loader() {
    for (name, file, want) in FILES {
        assert_eq!(dump(file).unwrap(), want, "{name}");
    }
}

#[test]
fn the_rest_of_the_header_and_the_tables() {
    let cro = FILES[0].1.as_cro().unwrap();
    assert_eq!(cro.name().unwrap(), b"Fixture");
    assert_eq!(cro.file_size() as usize, FILES[0].1.len());
    assert_eq!(
        (cro.next_module().unwrap(), cro.previous_module().unwrap()),
        (0, 0)
    );
    assert_eq!(
        (cro.bss_size().unwrap(), cro.fixed_size().unwrap()),
        (0x20, 0)
    );
    assert_eq!(cro.on_load().unwrap(), Some(Tag(0x200)));
    assert_eq!(
        (cro.on_exit().unwrap(), cro.on_unresolved().unwrap()),
        (None, None)
    );
    assert_eq!(cro.code(), (0x170, 0x100));
    assert_eq!(cro.data(), (0x2B0, 0x40));
    assert_eq!(cro.export_tree_count(), 3);
    assert_eq!(cro.static_anonymous_count(), 1);
    assert_eq!(
        (cro.static_patch_count(), cro.external_patch_count()),
        (2, 11)
    );
    let (a, b) = (cro.static_patch(0).unwrap(), cro.static_patch(1).unwrap());
    assert_eq!((a.kind, b.kind, b.source, b.shift), (ABSOLUTE, 3, 1, 8));
    // Segment 1 (read-only data) starts at 0x270: offset 4 in it.
    assert_eq!(cro.resolve(Tag(0x41)).unwrap(), 0x274);
    let segment = cro.segment(3).unwrap();
    assert_eq!((segment.kind, segment.size), (SegmentKind::Bss, 0x30));
    assert_eq!(
        (
            cro.indexed_import_count(),
            cro.anonymous_import_count(),
            cro.named_import_count()
        ),
        (2, 3, 2)
    );
    assert_eq!(cro.segment_count(), 4);
}

#[test]
fn other_files_are_rejected() {
    assert!(include_bytes!("../../../../testdata/cells.ncer")
        .as_cro()
        .is_err());
    assert!(FILES[0].1[..0x100].as_cro().is_err());
    assert!(matches!(
        FILES[0].1[..0x80].as_cro(),
        Err(Error::OutOfBounds { .. })
    ));
    let mut file = FILES[0].1.to_vec();
    file[0x80] = b'X';
    assert!(matches!(file.as_cro(), Err(Error::BadMagic { .. })));
}

fn put32(file: &mut [u8], at: usize, value: u32) {
    if at + 4 <= file.len() {
        file[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
}

#[test]
fn tables_and_sizes_that_do_not_fit_are_errors() {
    let f = FILES[0].1;
    // The file size: smaller than the header, and bigger than the file.
    for size in [0, 0x137, f.len() as u32 + 1, u32::MAX] {
        let mut file = f.to_vec();
        put32(&mut file, 0x90, size);
        assert!(file.as_cro().is_err(), "{size}");
    }
    // Tables of segments, exports, modules, external and internal patches with a count the file cannot hold.
    for at in [0xC8, 0xD0, 0xD8, 0xF0, 0xF8, 0x128] {
        let mut file = f.to_vec();
        put32(&mut file, at + 4, 0x0100_0000);
        assert!(file.as_cro().is_err(), "{at:#x}");
    }
    // The name outside the file, and a name that has no end.
    let mut file = f.to_vec();
    put32(&mut file, 0x84, f.len() as u32);
    assert!(file.as_cro().is_err());
    let mut file = f.to_vec();
    let end = file.len();
    file[end - 1] = 1;
    put32(&mut file, 0x84, end as u32 - 1);
    assert!(file.as_cro().is_err());
}

#[test]
fn entries_out_of_range_are_errors() {
    let cro = FILES[0].1.as_cro().unwrap();
    assert!(cro.segment(4).is_err() && cro.segment(usize::MAX).is_err());
    assert!(cro.named_export(3).is_err() && cro.indexed_export(2).is_err());
    assert!(cro.module(2).is_err() && cro.named_import(2).is_err());
    assert!(
        cro.internal_patch(4).is_err()
            && cro.static_patch(2).is_err()
            && cro.external_patch(11).is_err()
    );
    assert!(cro.external_patch(usize::MAX).is_err());
    assert!(cro.resolve(Tag(0xF)).is_err());
    assert!(cro.batch(0).next().unwrap().is_err());
    // A batch that does not start on a patch, and one that runs off the table.
    assert!(cro.batch(0x3680 + 1).next().unwrap().is_err());
    let table = 0x368u32;
    assert!(cro.batch(table + 1).next().unwrap().is_err());
    assert!(cro.batch(table).next().unwrap().is_ok());
    // The last patch of the table is not the end of a batch: the batch is an error, not an endless loop.
    let mut file = FILES[0].1.to_vec();
    for i in 0..11 {
        file[table as usize + i * 12 + 5] = 0;
    }
    let cro = file.as_cro().unwrap();
    let results: Vec<_> = cro.batch(table).collect();
    assert_eq!(results.len(), 12);
    assert!(results[..11].iter().all(Result::is_ok) && results[11].is_err());
    // Segment kinds that do not exist, a tag in a segment that is not there.
    let mut file = FILES[0].1.to_vec();
    put32(&mut file, 0x138 + 8, 4);
    let cro = file.as_cro();
    assert!(cro.is_err());
    // Names and symbol tables pointing outside their strings.
    let mut file = FILES[0].1.to_vec();
    put32(&mut file, 0x318, 0);
    assert!(file.as_cro().unwrap().named_export(0).is_err());
    let mut file = FILES[0].1.to_vec();
    put32(&mut file, 0x424, 0);
    assert!(file.as_cro().unwrap().module(0).is_err());
    let mut file = FILES[0].1.to_vec();
    put32(&mut file, 0x3EC + 4, 0x1000);
    assert!(file.as_cro().unwrap().named_import(0).is_err());
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    let Ok(cro) = data.as_cro() else { return };
    let _ = (
        cro.name(),
        cro.code(),
        cro.data(),
        cro.on_load(),
        cro.bss_size(),
    );
    for i in 0..cro.segment_count().min(100) {
        if let Ok(s) = cro.segment(i) {
            let _ = cro.resolve(Tag(s.size << 4 | i as u32));
        }
    }
    let mut seen = 0;
    for i in 0..cro.named_export_count().min(100) {
        if let Ok(e) = cro.named_export(i) {
            assert!(e.name.len() <= data.len());
            seen += 1;
        }
    }
    for i in 0..cro.indexed_export_count().min(100) {
        let _ = cro.indexed_export(i);
    }
    for i in 0..cro.named_import_count().min(100) {
        if let Ok((name, import)) = cro.named_import(i) {
            assert!(name.len() <= data.len());
            walk(&cro, import, data.len());
        }
    }
    for i in 0..cro.module_count().min(100) {
        if let Ok(module) = cro.module(i) {
            assert!(module.name.len() <= data.len());
            for import in cro
                .indexed_imports(&module)
                .chain(cro.anonymous_imports(&module))
                .take(200)
                .flatten()
            {
                walk(&cro, import, data.len());
            }
        }
    }
    for i in 0..cro.internal_patch_count().min(100) {
        let _ = cro.internal_patch(i);
    }
    for i in 0..cro.external_patch_count().min(100) {
        let _ = cro.external_patch(i);
        let _ = cro.static_patch(i);
    }
    assert!(seen <= 100);
}

/// A batch never has more patches than the table, so it cannot loop.
fn walk(cro: &cartnip_cro::Cro<&[u8]>, import: Import, len: usize) {
    let n = cro.batch(import.batch).count();
    assert!(n * 12 <= len + 12, "{n}");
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

/// Every word of the header set to extreme values, alone, and every pair of table fields (offset and count of
/// different tables, and the two of one table) set to the largest values together.
#[test]
fn every_header_word_alone_and_in_pairs() {
    for (_, file, _) in FILES {
        let words: Vec<usize> = (0x80..0x138).step_by(4).collect();
        for &a in &words {
            for value in [0u32, 1, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF] {
                let mut damaged = file.to_vec();
                put32(&mut damaged, a, value);
                use_it(&damaged);
            }
            for &b in words.iter().filter(|&&b| b > a) {
                for value in [0x7FFF_FFFFu32, 0xFFFF_FFFF] {
                    let mut damaged = file.to_vec();
                    put32(&mut damaged, a, value);
                    put32(&mut damaged, b, value);
                    use_it(&damaged);
                }
            }
        }
    }
}

/// Many exports that point at one long name: each name is a view of the file, so the bytes handed out
/// for all of them cost nothing (the crate is `no_std` without `alloc`).
#[test]
fn many_exports_pointing_at_one_long_name() {
    let (count, name_len) = (2000u32, 4000u32);
    let mut file = vec![0u8; 0x138];
    file[0x80..0x84].copy_from_slice(b"CRO0");
    let table = file.len() as u32;
    for _ in 0..count {
        file.extend_from_slice(&(table + count * 8).to_le_bytes());
        file.extend_from_slice(&0u32.to_le_bytes());
    }
    let strings = file.len() as u32;
    file.extend(std::iter::repeat_n(b'n', name_len as usize));
    file.push(0);
    let size = file.len() as u32;
    for (at, value) in [
        (0x84, strings),
        (0x90, size),
        (0xD0, table),
        (0xD4, count),
        (0xE0, strings),
        (0xE4, name_len + 1),
    ] {
        put32(&mut file, at, value);
    }
    let cro = file.as_cro().unwrap();
    let mut handed_out = 0;
    for i in 0..cro.named_export_count() {
        let e = cro.named_export(i).unwrap();
        assert_eq!(e.name.len() as u32, name_len);
        handed_out += e.name.len();
    }
    assert_eq!(handed_out, (count * name_len) as usize);
    assert!(file.len() < (count * 8 + name_len) as usize + 0x200);
}

#[test]
fn a_cut_file_is_an_error_and_not_certain() {
    use cartnip_core::{Confidence, Probe};
    for (_, file, _) in FILES {
        for cut in [file.len() - 1, file.len() - 12, 0x137] {
            let short = &file[..cut];
            assert!(short.as_cro().is_err(), "cut at {cut}");
            assert_ne!(cartnip_cro::Cro::probe(&short), Confidence::Certain);
        }
        assert_eq!(cartnip_cro::Cro::probe(&file), Confidence::Certain);
    }
}

/// Counts the bytes that are read.
#[derive(Debug)]
struct Counting {
    data: Vec<u8>,
    read: std::cell::Cell<u64>,
}

impl cartnip_core::Source for Counting {
    fn size(&self) -> u64 {
        self.data.len() as u64
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> cartnip_core::Result<()> {
        self.read.set(self.read.get() + buf.len() as u64);
        self.data.read_at(offset, buf)
    }
}

/// A file with `count` names that are all the same text of `len` bytes.
fn long_names(count: u32, len: usize) -> Vec<u8> {
    let text = [&vec![b'n'; len][..], b"\0\0\0\0"].concat();
    let mut data = vec![0; 0x138];
    data[0x80..0x84].copy_from_slice(b"CRO0");
    let strings = 0x138 + count * 8;
    for _ in 0..count {
        data.extend(strings.to_le_bytes());
        data.extend([0; 4]);
    }
    data.extend(&text);
    let size = data.len() as u32;
    // The module itself has no name: a zero in the header.
    for (at, value) in [
        (0x84, 0),
        (0x90, size),
        (0xD0, 0x138),
        (0xD4, count),
        (0xE0, strings),
        (0xE4, text.len() as u32),
    ] {
        put32(&mut data, at, value);
    }
    data
}

#[test]
fn names_are_looked_for_in_a_bounded_part_of_the_file() {
    const COUNT: u32 = 2000;
    let source = Counting {
        data: long_names(COUNT, 1 << 20),
        read: Default::default(),
    };
    let view = cartnip_core::View::new(&source);
    let list = view.as_cro().unwrap();
    source.read.set(0);
    for i in 0..COUNT as usize {
        assert_eq!(
            list.named_export(i).unwrap_err(),
            Error::Unsupported("text is too long")
        );
    }
    // The limit, and a little for the offsets of each.
    assert!(source.read.get() <= u64::from(COUNT) * (0x1000 + 64));
    // One byte less than the limit is a name.
    let data = long_names(1, 4095);
    let view = &data[..];
    let list = view.as_cro().unwrap();
    let i = 0;
    assert_eq!(list.named_export(i).unwrap().name.len(), 4095);
}
