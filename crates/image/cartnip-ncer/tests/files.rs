//! The cell files `cells*.ncer` are written by our own fixture script, because no tool writes NCER
//! files. What they mean is read by Nds4j 1.0.0 (`CellBank`, Java), which wrote `*.dump` from
//! them: the number of cells, each cell's bounds and each object's position, size, flags, tile and
//! palette. Those dumps are compared here, field by field. Not compared with anything independent:
//! `tile_step`, which Nds4j scales differently for 256-colour objects, the bounds flag (Nds4j
//! tests for any non-zero value, we test the lowest bit) and the forbidden shape. The optional
//! name and extension sections are not read, and Nds4j refuses a file when they are wrong.
//! Not tried on real files by this test.

use cartnip_ncer::{NcerExt, Object};
use cartnip_tiles::{Depth, Tiles};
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
                let tiles = [0x21; 4096];
                for (depth, step) in [(Depth::Bpp4, ncer.tile_step()), (Depth::Bpp8, None)] {
                    if let Ok((image, _)) = cell.to_image(&Tiles::new(&tiles[..], depth), step) {
                        // Positions have 9 and 8 bits, and an object is at most 64 pixels, in the middle of 128.
                        assert!(image.width <= 640 && image.height <= 384);
                        assert_eq!(image.pixels.len(), image.width * image.height);
                    }
                }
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

/// A cell file with one cell.
fn file(objects: &[[u16; 3]]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend([1u16, 0].iter().flat_map(|v| v.to_le_bytes()));
    body.extend([0x18u32, 0, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()));
    body.extend((objects.len() as u32).to_le_bytes());
    body.extend(0u32.to_le_bytes());
    body.extend(objects.iter().flatten().flat_map(|v| v.to_le_bytes()));
    let mut out = b"RECN\xFF\xFE\x00\x01".to_vec();
    out.extend((body.len() as u32 + 24).to_le_bytes());
    out.extend([16, 0, 1, 0]);
    out.extend(b"KBEC");
    out.extend((body.len() as u32 + 8).to_le_bytes());
    out.extend(body);
    out
}

/// The colour that the hardware shows at a place: that of the first object, by priority and then by order, that is
/// not transparent there. Written from the description of the hardware, and not from the crate.
fn shown(
    objects: &[[u16; 3]],
    data: &[u8],
    eight: bool,
    step: Option<usize>,
    x: i32,
    y: i32,
) -> u8 {
    let sizes = [
        [(8, 8), (16, 16), (32, 32), (64, 64)],
        [(16, 8), (32, 8), (32, 16), (64, 32)],
        [(8, 16), (8, 32), (16, 32), (32, 64)],
    ];
    for priority in 0..4 {
        for &[a, b, c] in objects {
            if c >> 10 & 3 != priority {
                continue;
            }
            let (w, h): (i32, i32) = sizes[usize::from(a >> 14)][usize::from(b >> 14)];
            let mut left = i32::from(b & 0x1FF);
            let mut top = i32::from(a & 0xFF);
            left -= if left > 255 { 512 } else { 0 };
            top -= if top > 127 { 256 } else { 0 };
            let turns = a & 0x100 != 0;
            if turns && a & 0x200 != 0 {
                (left, top) = (left + w / 2, top + h / 2);
            }
            let (mut u, mut v) = (x - left, y - top);
            if !(0..w).contains(&u) || !(0..h).contains(&v) {
                continue;
            }
            if !turns && b & 0x1000 != 0 {
                u = w - 1 - u;
            }
            if !turns && b & 0x2000 != 0 {
                v = h - 1 - v;
            }
            let (u, v, w) = (u as usize, v as usize, w as usize);
            let size = if eight { 64 } else { 32 };
            let row = if step.is_some() { w / 8 * size } else { 1024 };
            let tile = usize::from(c & 0x3FF) * step.unwrap_or(32) + v / 8 * row + u / 8 * size;
            if tile + size > data.len() {
                continue;
            }
            let pixel = v % 8 * 8 + u % 8;
            let color = if eight {
                data[tile + pixel]
            } else {
                data[tile + pixel / 2] >> (pixel % 2 * 4) & 15
            };
            if color != 0 {
                return if eight {
                    color
                } else {
                    (c >> 12) as u8 * 16 + color
                };
            }
        }
    }
    0
}

#[test]
fn cells_are_drawn_as_the_hardware_does() {
    let mut seed = 1u32;
    let mut random = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as u16
    };
    // Half of the colours are transparent.
    let data: Vec<u8> = (0..0x6000)
        .map(|_| random() as u8 & random() as u8)
        .collect();
    let mut colored = 0;
    for round in 0..40 {
        let objects: Vec<_> = (0..1 + random() % 6)
            .map(|_| {
                let (shape, size) = (random() % 3, random() % 4);
                let y = (random() % 80 + 216) & 0xFF;
                let x = (random() % 100 + 462) & 0x1FF;
                [
                    shape << 14 | random() & 0x300 | y,
                    size << 14 | random() & 0x3000 | x,
                    random() & 0xFCFF,
                ]
            })
            .collect();
        let file = file(&objects);
        let cell = file.as_ncer().unwrap().get(0).unwrap();
        let eight = round % 2 == 1;
        let depth = if eight { Depth::Bpp8 } else { Depth::Bpp4 };
        for step in [None, Some(32), Some(64), Some(128), Some(256)] {
            let (image, [left, top]) = cell.to_image(&Tiles::new(&data[..], depth), step).unwrap();
            let (right, bottom) = (
                i32::from(left) + image.width as i32,
                i32::from(top) + image.height as i32,
            );
            for y in i32::from(top) - 8..bottom + 8 {
                for x in i32::from(left) - 8..right + 8 {
                    let (px, py) = (x - i32::from(left), y - i32::from(top));
                    let inside = (0..image.width as i32).contains(&px)
                        && (0..image.height as i32).contains(&py);
                    let got = if inside {
                        image.pixels[py as usize * image.width + px as usize]
                    } else {
                        0
                    };
                    let want = shown(&objects, &data, eight, step.map(|s| s as usize), x, y);
                    assert_eq!(got, want, "{x} {y} of {objects:x?}, {step:?}");
                    colored += usize::from(got != 0);
                }
            }
        }
    }
    assert!(colored > 100_000, "{colored}");
}

#[test]
fn cells_that_cannot_be_drawn() {
    let tiles = Tiles::new(&[0x11; 64][..], Depth::Bpp4);
    let draw = |objects: &[[u16; 3]]| {
        file(objects)
            .as_ncer()
            .unwrap()
            .get(0)
            .unwrap()
            .to_image(&tiles, None)
    };
    let (empty, _) = draw(&[]).unwrap();
    assert_eq!((empty.width, empty.height), (0, 0));
    assert!(draw(&[[0xC000, 0, 0]]).is_err());
    assert!(draw(&[[0, 0, 0]; 1024]).is_ok());
    assert!(draw(&[[0, 0, 0]; 1025]).is_err());
}
