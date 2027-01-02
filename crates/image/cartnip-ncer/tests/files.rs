//! The cell files `cells*.ncer` are written by our own fixture script, because no tool writes NCER
//! files. What they mean is read by Nds4j 1.0.0 (`CellBank`, Java), which wrote `*.dump` from
//! them: the number of cells, each cell's bounds and each object's position, size, flags, tile and
//! palette. Those dumps are compared here, field by field. Not compared with anything independent:
//! `tile_step`, which Nds4j scales differently for 256-colour objects, the bounds flag (Nds4j
//! tests for any non-zero value, we test the lowest bit) and the forbidden shape. The optional
//! name and extension sections are not read, and Nds4j refuses a file when they are wrong.
//! Not tried on real files by this test.

use cartnip_ncer::{NcerExt, Object};
use std::fmt::Write;

const FILES: [(&str, &[u8], &str); 4] = [
    (
        "cells",
        include_bytes!("../../../../testdata/cells.ncer"),
        include_str!("../../../../testdata/cells.ncer.dump"),
    ),
    (
        "cells_small",
        include_bytes!("../../../../testdata/cells_small.ncer"),
        include_str!("../../../../testdata/cells_small.ncer.dump"),
    ),
    (
        "cells_named",
        include_bytes!("../../../../testdata/cells_named.ncer"),
        include_str!("../../../../testdata/cells_named.ncer.dump"),
    ),
    (
        "cells_none",
        include_bytes!("../../../../testdata/cells_none.ncer"),
        include_str!("../../../../testdata/cells_none.ncer.dump"),
    ),
];

/// Writes a file the way `tools/DumpNcer.java` does.
fn dump(data: &[u8]) -> String {
    let ncer = data.as_ncer().unwrap();
    let mut out = format!("cells {}\n", ncer.len());
    for i in 0..ncer.len() {
        let cell = ncer.get(i).unwrap();
        let objects = cell.objects().collect::<Result<Vec<_>, _>>().unwrap();
        write!(out, "cell {}", objects.len()).unwrap();
        if let Some([l, t, r, b]) = cell.bounds {
            write!(out, " bounds {l} {t} {r} {b}").unwrap();
        }
        out.push('\n');
        for o in objects {
            let (w, h) = o.size().unwrap();
            writeln!(
                out,
                " obj x {} y {} size {w}x{h} affine {} double {} flipx {} flipy {} bpp8 {} tile {} pal {}",
                o.x(),
                o.y(),
                o.is_affine() as u8,
                o.is_double_size() as u8,
                o.flip_x() as u8,
                o.flip_y() as u8,
                o.is_8bpp() as u8,
                o.tile(),
                o.palette()
            )
            .unwrap();
        }
    }
    out
}

#[test]
fn cells_and_objects_like_nds4j() {
    for (name, file, want) in FILES {
        assert_eq!(dump(file), want, "{name}");
    }
}

#[test]
fn the_mapping_sets_the_tile_step() {
    let steps: Vec<_> = FILES
        .iter()
        .map(|(_, file, _)| file.as_ncer().unwrap().tile_step())
        .collect();
    // Mappings 0, 2, 4 and 0.
    assert_eq!(steps, [Some(32), Some(128), None, Some(32)]);
}

#[test]
fn the_forbidden_shape_has_no_size() {
    assert_eq!(Object([0xC000, 0, 0]).size(), None);
}

#[test]
fn other_files_are_rejected() {
    assert!(include_bytes!("../../../../testdata/sprite4.ncgr")
        .as_ncer()
        .is_err());
    assert!(FILES[0].1[..0x20].as_ncer().is_err());
    // A cell count that does not fit.
    let mut file = FILES[0].1.to_vec();
    file[0x18..0x1A].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(file.as_ncer().is_err());
}

#[test]
fn cells_and_objects_out_of_range_are_errors() {
    let ncer = FILES[0].1.as_ncer().unwrap();
    assert!(ncer.get(ncer.len()).is_err());
    assert!(ncer.get(usize::MAX).is_err());
    // An object offset past the end of the file.
    let mut file = FILES[0].1.to_vec();
    file[0x18 + 0x18 + 4..0x18 + 0x18 + 8].copy_from_slice(&u32::MAX.to_le_bytes());
    let ncer = file.as_ncer().unwrap();
    assert!(ncer.get(0).is_err());
    assert!(ncer.get(1).is_ok());
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    if let Ok(ncer) = data.as_ncer() {
        let _ = ncer.tile_step();
        assert!(!ncer.is_empty() || ncer.get(0).is_err());
        for i in 0..ncer.len().min(1000) {
            if let Ok(cell) = ncer.get(i) {
                let objects = cell.objects().filter_map(Result::ok).count();
                // Six bytes each.
                assert!(objects * 6 <= data.len());
                for o in cell.objects().filter_map(Result::ok) {
                    let _ = (o.size(), o.x(), o.y(), o.tile(), o.palette());
                }
            }
        }
        let _ = ncer.get(usize::MAX);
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

/// A file cut inside the `KBEC` section is cut: the objects at its end are gone.
#[test]
fn a_cut_file_is_an_error_and_not_certain() {
    use cartnip_core::{Confidence, Probe};
    for (_, file, _) in FILES {
        // `KBEC` is the first section: it starts at 0x10 and says how long it is.
        let end = 0x10 + u32::from_le_bytes(file[0x14..0x18].try_into().unwrap()) as usize;
        for cut in [end - 1, end - 8, end - 16] {
            let short = &file[..cut];
            assert!(short.as_ncer().is_err(), "cut at {cut}");
            assert_ne!(cartnip_ncer::Ncer::probe(&short), Confidence::Certain);
        }
    }
}
