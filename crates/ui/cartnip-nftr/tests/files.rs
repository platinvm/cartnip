//! The fonts `font*.nftr` are written by our own fixture script, because no tool writes NFTR files.
//! What they mean is read by two independent readers, which wrote the `*.nds4j` and `*.ninty` dumps
//! next to them: Nds4j (`NitroFont`, Java) and NintyFont (its NFTR classes, C++). Those dumps are
//! compared here, line by line: the fields of `FINF` and `CGLP`, the glyph of every code, the widths of
//! every glyph and (Nds4j only) a checksum of the pixels of every glyph. The blocks themselves (ranges
//! and kinds of the width and map blocks) are not part of the API, so those lines are not compared.
//! Nds4j does not know the widths stored in the cells, so it has no dump of `font_cells.nftr`.
//! Not tried on real files by this test.

use cartnip_nftr::{Encoding, Nftr, NftrExt};
use std::fmt::Write;

const FILES: [(&str, &[u8], Option<&str>, &str); 4] = [
    (
        "font",
        include_bytes!("../../../../testdata/font.nftr"),
        Some(include_str!("../../../../testdata/font.nftr.nds4j")),
        include_str!("../../../../testdata/font.nftr.ninty"),
    ),
    (
        "font_1bit",
        include_bytes!("../../../../testdata/font_1bit.nftr"),
        Some(include_str!("../../../../testdata/font_1bit.nftr.nds4j")),
        include_str!("../../../../testdata/font_1bit.nftr.ninty"),
    ),
    (
        "font_bare",
        include_bytes!("../../../../testdata/font_bare.nftr"),
        Some(include_str!("../../../../testdata/font_bare.nftr.nds4j")),
        include_str!("../../../../testdata/font_bare.nftr.ninty"),
    ),
    (
        "font_cells",
        include_bytes!("../../../../testdata/font_cells.nftr"),
        None,
        include_str!("../../../../testdata/font_cells.nftr.ninty"),
    ),
];

/// The lines of the dumps that the API can produce: without the blocks, and for NintyFont without
/// the checksums.
fn comparable(dump: &str) -> String {
    dump.lines()
        .filter(|l| !l.starts_with("cwdh ") && !l.starts_with("cmap "))
        .fold(String::new(), |mut s, l| {
            writeln!(s, "{l}").unwrap();
            s
        })
}

fn finf_and_cglp<B: cartnip_core::Bytes>(font: &Nftr<B>) -> String {
    let w = font.default_width();
    let encoding = match font.encoding() {
        Encoding::Utf8 => 0,
        Encoding::Unicode => 1,
        Encoding::ShiftJis => 2,
        Encoding::Cp1252 => 3,
        _ => unreachable!(),
    };
    let mut out = format!(
        "finf type 0 line_feed {} default {} {},{},{} encoding {encoding}",
        font.line_feed(),
        font.default_glyph(),
        w.left,
        w.glyph,
        w.advance
    );
    match (font.height(), font.width(), font.ascent()) {
        (Some(h), Some(w), Some(a)) => writeln!(out, " height {h} width {w} ascent {a}").unwrap(),
        _ => out.push_str(" height - width - ascent -\n"),
    }
    let (cw, ch) = font.cell_size();
    writeln!(
        out,
        "cglp cell {cw}x{ch} size {} baseline {} max_width {} depth {} rotation {} glyphs {}",
        font.cell_bytes(),
        font.baseline(),
        font.max_char_width(),
        font.depth(),
        font.flags(),
        font.glyph_count()
    )
    .unwrap();
    out
}

/// Writes what the reader named by `style` writes, from our crate.
fn dump(data: &[u8], style: &str) -> String {
    let font = data.as_nftr().unwrap();
    let mut out = String::new();
    if style == "ninty" {
        writeln!(out, "version 0x{:04x}", font.version()).unwrap();
    }
    out += &finf_and_cglp(&font);
    if style == "ninty" {
        writeln!(out, "inline_widths {}", font.has_cell_widths() as u8).unwrap();
    }
    for code in 0..=0xFFFFu32 {
        if let Some(glyph) = font.glyph_index(code).unwrap() {
            writeln!(out, "code {code} glyph {glyph}").unwrap();
        }
    }
    let (w, h) = font.cell_size();
    let max = (1u32 << font.depth()) - 1;
    for glyph in 0..font.glyph_count() as u16 {
        // NintyFont gives no widths for glyphs beyond its tables, Nds4j no widths outside its blocks.
        if !font.has_cell_widths() && !covered(&font, glyph) {
            writeln!(out, "width {glyph} -").unwrap();
        } else {
            let c = font.char_width(glyph).unwrap();
            writeln!(out, "width {glyph} {} {} {}", c.left, c.glyph, c.advance).unwrap();
        }
        if style == "nds4j" {
            let mut hash = 0x811C_9DC5u32;
            for y in 0..h {
                for x in 0..w {
                    let v = u32::from(font.pixel(glyph, x, y).unwrap());
                    assert!(v <= max);
                    hash = (hash ^ v).wrapping_mul(0x0100_0193);
                }
            }
            writeln!(out, "pixels {glyph} {hash:08x}").unwrap();
        }
    }
    out
}

/// Whether a width block has the glyph: the width is not the default.
fn covered<B: cartnip_core::Bytes>(font: &Nftr<B>, glyph: u16) -> bool {
    font.own_width(glyph).unwrap().is_some()
}

#[test]
fn fields_codes_widths_and_pixels_like_nds4j() {
    for (name, file, nds4j, _) in FILES {
        if let Some(want) = nds4j {
            assert_eq!(dump(file, "nds4j"), comparable(want), "{name}");
        }
    }
}

#[test]
fn fields_codes_and_widths_like_nintyfont() {
    for (name, file, _, want) in FILES {
        let got = dump(file, "ninty");
        let want = comparable(want);
        assert_eq!(got, want, "{name}");
    }
}

fn font() -> Vec<u8> {
    FILES[0].1.to_vec()
}

fn put16(file: &mut [u8], at: usize, value: u16) {
    if at + 2 > file.len() {
        return;
    }
    file[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn put32(file: &mut [u8], at: usize, value: u32) {
    if at + 4 > file.len() {
        return;
    }
    file[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// Where the block `tag` starts in a font of our script: blocks are 4-aligned.
fn block(file: &[u8], tag: &[u8; 4], n: usize) -> usize {
    let (mut at, mut seen) = (16, 0);
    loop {
        let size = u32::from_le_bytes(file[at + 4..at + 8].try_into().unwrap()) as usize;
        if &file[at..at + 4] == tag {
            if seen == n {
                return at;
            }
            seen += 1;
        }
        at = (at + size + 3) & !3;
    }
}

#[test]
fn other_files_are_rejected() {
    use cartnip_core::Error;
    assert!(include_bytes!("../../../../testdata/sprite4.ncgr")
        .as_nftr()
        .is_err());
    assert!(font()[..0x20].as_nftr().is_err());
    let f = font();
    let mut bad = f.clone();
    bad[4..6].copy_from_slice(&[0xFE, 0xFF]);
    assert!(matches!(bad.as_nftr(), Err(Error::Invalid(_))));
    let mut bad = f.clone();
    put16(&mut bad, 12, 32);
    assert!(matches!(bad.as_nftr(), Err(Error::Invalid(_))));
    // FINF: size, type (1 is a texture font, which is not read), encoding.
    let mut bad = f.clone();
    put32(&mut bad, 20, 0x1D);
    assert!(bad.as_nftr().is_err());
    let mut bad = f.clone();
    bad[24] = 1;
    assert!(matches!(bad.as_nftr(), Err(Error::Unsupported(_))));
    bad[24] = 2;
    assert!(bad.as_nftr().is_err());
    let mut bad = f.clone();
    bad[24 + 7] = 4;
    assert!(matches!(bad.as_nftr(), Err(Error::Invalid(_))));
    // FINF pointers: the glyph block, the first of the widths and of the maps.
    for at in [24 + 8, 24 + 12, 24 + 16] {
        for value in [0x11, 0x12345, u32::MAX] {
            let mut bad = f.clone();
            put32(&mut bad, at, value);
            assert!(bad.as_nftr().is_err(), "{at} {value}");
        }
    }
    // CGLP: depth, empty cell, cell smaller than its pixels.
    let cglp = block(&f, b"PLGC", 0) + 8;
    for (at, value) in [(6, 3u8), (6, 0), (0, 0), (1, 0)] {
        let mut bad = f.clone();
        bad[cglp + at] = value;
        assert!(bad.as_nftr().is_err(), "{at} {value}");
    }
    let mut bad = f.clone();
    put16(&mut bad, cglp + 2, 3);
    assert!(bad.as_nftr().is_err());
    // A block count the file cannot hold, and the first block not FINF.
    let mut bad = f.clone();
    put16(&mut bad, 14, 200);
    assert!(bad.as_nftr().is_err());
    let mut bad = f.clone();
    bad[16..20].copy_from_slice(b"PLGC");
    assert!(bad.as_nftr().is_err());
}

#[test]
fn the_size_in_the_header_is_ignored() {
    // As in the real fonts of Pokemon Black, where it is smaller than the file.
    for size in [0u32, 16, 100, 0x1000_0000] {
        let mut file = font();
        put32(&mut file, 8, size);
        assert_eq!(dump(&file, "nds4j"), dump(&font(), "nds4j"), "{size}");
    }
}

#[test]
fn a_chain_that_leads_nowhere_stops_and_one_that_loops_is_an_error() {
    let f = font();
    let first = block(&f, b"HDWC", 0);
    let second = block(&f, b"HDWC", 1);
    // A next that is not a block ends the chain: glyphs of the second block get the default.
    for next in [0x10, 0, u32::MAX, 3] {
        let mut file = f.clone();
        put32(&mut file, first + 8 + 4, next);
        let font = file.as_nftr().unwrap();
        assert!(font.own_width(0).unwrap().is_some());
        assert_eq!(font.own_width(40).unwrap(), None, "{next}");
        assert_eq!(font.char_width(40).unwrap(), font.default_width());
    }
    // A next that leads back is a loop.
    let mut file = f.clone();
    put32(&mut file, second + 8 + 4, first as u32 + 8);
    let font = file.as_nftr().unwrap();
    assert!(font.own_width(0).is_ok());
    // Glyph 59 is in the second block; a glyph in neither block would walk the loop.
    put16(&mut file, first + 8, 5);
    put16(&mut file, second + 8, 5);
    put16(&mut file, first + 10, 4);
    let font = file.as_nftr().unwrap();
    assert!(font.own_width(7).is_err());
    // Same for the maps, where a code in no map walks the whole chain.
    let mut file = f.clone();
    let (a, b) = (block(&f, b"PAMC", 0), block(&f, b"PAMC", 3));
    put32(&mut file, b + 8 + 8, a as u32 + 8);
    let font = file.as_nftr().unwrap();
    assert!(font.glyph_index(0x7777).is_err());
}

#[test]
fn maps_and_widths_out_of_range_are_errors() {
    let f = font();
    let direct = block(&f, b"PAMC", 0);
    // A code range backwards, an unknown method, a glyph index past the glyphs and past 16 bits.
    let mut file = f.clone();
    put16(&mut file, direct + 8, 0x60);
    assert!(file.as_nftr().unwrap().glyph_index(0x30).is_err());
    let mut file = f.clone();
    put16(&mut file, direct + 8 + 4, 9);
    assert!(file.as_nftr().unwrap().glyph_index(0x30).is_err());
    let mut file = f.clone();
    put16(&mut file, direct + 8 + 12, 1000);
    assert!(file.as_nftr().unwrap().glyph_index(0x30).is_err());
    let mut file = f.clone();
    put16(&mut file, direct + 8 + 12, 0xFFF0);
    assert!(file.as_nftr().unwrap().glyph_index(0x30).is_err());
    // A scan with more pairs than the block has.
    let scan = block(&f, b"PAMC", 3);
    let mut file = f.clone();
    put16(&mut file, scan + 8 + 12, 0xFFFF);
    assert!(file.as_nftr().unwrap().glyph_index(0x9000).is_err());
    // A table that goes past its block.
    let table = block(&f, b"PAMC", 1);
    let mut file = f.clone();
    put16(&mut file, table + 8 + 2, 0xFFFF);
    assert!(file.as_nftr().unwrap().glyph_index(0x3041).is_err());
    // Widths for more glyphs than the block has.
    let widths = block(&f, b"HDWC", 0);
    let mut file = f.clone();
    put16(&mut file, widths + 8 + 2, 0x7FFF);
    let font = file.as_nftr().unwrap();
    assert!(font.own_width(3).is_err());
    assert!(font.own_width(60).is_err());
}

#[test]
fn a_code_the_first_map_has_wins_and_a_missing_entry_goes_on() {
    let font = FILES[0].1.as_nftr().unwrap();
    // 0x20 is in the first map (glyph 0) and in the scan (glyph 39).
    assert_eq!(font.glyph_index(0x20).unwrap(), Some(0));
    // 0x51 is only in the overlapping map (0x40 to 0x60, from glyph 6).
    assert_eq!(font.glyph_index(0x51).unwrap(), Some(6 + 0x11));
    assert_eq!(font.glyph_index(0x9FFF).unwrap(), Some(7));
    assert_eq!(font.glyph_index(0x7777).unwrap(), None);
    assert_eq!(font.glyph_index(0x1_0020).unwrap(), None);
}

#[test]
fn pixels_and_glyphs_are_checked() {
    let font = FILES[0].1.as_nftr().unwrap();
    let (w, h) = font.cell_size();
    assert!(font.pixel(0, w, 0).is_err() && font.pixel(0, 0, h).is_err());
    assert!(font.pixel(60, 0, 0).is_err() && font.glyph_bitmap(60).is_err());
    assert!(font.char_width(60).is_err() && font.char_width(u16::MAX).is_err());
    // Glyph 0's first pixels are the top bits of its first byte.
    let first = font.glyph_bitmap(0).unwrap()[0];
    assert_eq!(font.pixel(0, 0, 0).unwrap(), first >> 6);
    assert_eq!(font.pixel(0, 1, 0).unwrap(), first >> 4 & 3);
    // Glyphs that are rotated are not read.
    let mut file = FILES[0].1.to_vec();
    let cglp = block(&file, b"PLGC", 0) + 8;
    file[cglp + 7] = 1;
    let font = file.as_nftr().unwrap();
    assert_eq!(font.flags(), 1);
    assert!(matches!(
        font.pixel(0, 0, 0),
        Err(cartnip_core::Error::Unsupported(_))
    ));
    assert!(font.glyph_bitmap(0).is_ok());
}

#[test]
fn cell_widths_are_read_from_the_cells() {
    let font = FILES[3].1.as_nftr().unwrap();
    assert!(font.has_cell_widths() && font.cell_bytes() == 48);
    // The bitmap does not include them.
    assert_eq!(font.glyph_bitmap(0).unwrap().len(), 45);
    assert!(!FILES[0].1.as_nftr().unwrap().has_cell_widths());
    // The block that has no glyphs (first after last) is skipped.
    assert_eq!(FILES[3].1.as_nftr().unwrap().glyph_count(), 100);
}

#[test]
fn fonts_without_widths_or_maps_use_the_default() {
    let font = FILES[2].1.as_nftr().unwrap();
    assert_eq!(font.glyph_index(0x41).unwrap(), None);
    assert_eq!(font.own_width(0).unwrap(), None);
    assert_eq!(font.char_width(2).unwrap(), font.default_width());
    assert_eq!(
        (font.height(), font.width(), font.ascent()),
        (None, None, None)
    );
    let v2 = FILES[1].1.as_nftr().unwrap();
    assert_eq!(
        (v2.version(), v2.height(), v2.width(), v2.ascent()),
        (0x0102, Some(10), Some(8), Some(7))
    );
    assert_eq!(v2.depth(), 1);
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    if let Ok(font) = data.as_nftr() {
        let _ = (
            font.version(),
            font.encoding(),
            font.line_feed(),
            font.default_glyph(),
        );
        let _ = (
            font.default_width(),
            font.height(),
            font.baseline(),
            font.flags(),
        );
        let glyphs = font.glyph_count().min(200) as u16;
        assert!(u64::from(font.glyph_count()) * 2 <= data.len() as u64 * 8);
        for code in (0..=0xFFFFu32)
            .step_by(97)
            .chain([0x20, 0x41, 0x3041, 0x4E00, 0x9FFF, 0xFFFF])
        {
            let _ = font.glyph_index(code);
        }
        for glyph in (0..glyphs).chain([u16::MAX]) {
            let _ = font.char_width(glyph);
            let _ = font.own_width(glyph);
            if let Ok(bitmap) = font.glyph_bitmap(glyph) {
                assert!(bitmap.len() <= data.len());
            }
            let (w, h) = font.cell_size();
            let _ = font.pixel(glyph, w - 1, h - 1);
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

/// Every 16-bit and 32-bit word set to extreme values, in all four fonts except where the pixels
/// and width entries are (most of the file): the structure is in the first bytes of each block.
#[test]
fn every_word_set_to_extreme_values() {
    for (_, file, _, _) in FILES {
        let starts = block_starts(file);
        for &start in &starts {
            for i in (start..(start + 0x30).min(file.len())).step_by(2) {
                for value in [0u16, 0x7FFF, 0x8000, 0xFFFF] {
                    let mut damaged = file.to_vec();
                    put16(&mut damaged, i, value);
                    use_it(&damaged);
                }
                if i + 4 <= file.len() {
                    for value in [0x7FFF_FFFFu32, 0xFFFF_FFFF, 0x8000_0000] {
                        let mut damaged = file.to_vec();
                        put32(&mut damaged, i, value);
                        use_it(&damaged);
                    }
                }
            }
        }
    }
}

fn block_starts(file: &[u8]) -> Vec<usize> {
    let count = u16::from_le_bytes([file[14], file[15]]);
    let (mut at, mut out) = (16, vec![0]);
    for _ in 0..count {
        out.push(at);
        let size = u32::from_le_bytes(file[at + 4..at + 8].try_into().unwrap()) as usize;
        at = (at + size + 3) & !3;
    }
    out
}

/// Pairs of fields set to the largest values together: the counts, ranges, sizes and pointers of
/// `FINF`, `CGLP` and the first width and map blocks.
#[test]
fn every_pair_of_header_words_set_together() {
    for (_, file, _, _) in FILES {
        let mut words: Vec<usize> = (0..0x60.min(file.len())).step_by(2).collect();
        for tag in [b"HDWC", b"PAMC"] {
            if file.windows(4).any(|w| w == tag) {
                let at = block(file, tag, 0);
                words.extend((at..at + 0x14).step_by(2));
            }
        }
        for &a in &words {
            for &b in words.iter().filter(|&&b| b > a) {
                for value in [0x7FFFu16, 0xFFFF] {
                    let mut damaged = file.to_vec();
                    put16(&mut damaged, a, value);
                    put16(&mut damaged, b, value);
                    use_it(&damaged);
                }
            }
        }
    }
}

/// The crate allocates nothing (it is `no_std` without `alloc`): a range of 65536 codes or glyphs only
/// costs what the file has, and a block that cannot hold it is an error.
#[test]
fn big_ranges_are_checked_against_the_block() {
    let mut file = font();
    let table = block(&file, b"PAMC", 1);
    put16(&mut file, table + 8, 0);
    put16(&mut file, table + 10, 0xFFFF);
    assert!(file.as_nftr().unwrap().glyph_index(0x8000).is_err());
    let widths = block(&file, b"HDWC", 0);
    let mut file = font();
    put16(&mut file, widths + 8, 0);
    put16(&mut file, widths + 10, 0xFFFF);
    assert!(file.as_nftr().unwrap().own_width(59).is_err());
}

#[test]
fn a_cut_file_is_an_error_and_not_certain() {
    use cartnip_core::{Confidence, Probe};
    for (_, file, _, _) in FILES {
        let starts = block_starts(file);
        let end = *starts.last().unwrap();
        let size = u32::from_le_bytes(file[end + 4..end + 8].try_into().unwrap()) as usize;
        for cut in [end + size - 1, end + size - 4, end + 8] {
            let short = &file[..cut];
            assert!(short.as_nftr().is_err(), "cut at {cut}");
            assert_ne!(Nftr::probe(&short), Confidence::Certain);
        }
        assert_eq!(Nftr::probe(&file), Confidence::Certain);
    }
    assert_eq!(Nftr::probe(&&b"NARC"[..]), Confidence::No);
}
