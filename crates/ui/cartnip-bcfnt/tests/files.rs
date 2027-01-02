//! The expected maps come from `bcfnt2charset` (dnasdw's 3dsfont), the glyph lookup, widths and
//! cell positions from libctru's font code, see `tools/make_fixtures.py`.

use cartnip_bcfnt::{BcfntExt, CharWidth, Encoding, SheetFormat};
use cartnip_core::Error;

macro_rules! file {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!("../../../../testdata/", $name)).as_slice(),
            include_str!(concat!("../../../../testdata/", $name, ".ctru")),
        )
    };
}

/// Where the pointers to the first CWDH and CMAP blocks are: in FINF, which follows the 0x14-byte
/// header and its own 8 bytes.
const WIDTHS: usize = 0x14 + 8 + 0xC;
const MAPS: usize = 0x14 + 8 + 0x10;

const FILES: [(&str, &[u8], &str); 4] = [
    file!("maps.bcfnt"),
    file!("overlap.bcfnt"),
    file!("la4.bcfnt"),
    file!("rgba8.bcfnt"),
];

/// The glyph of every code, as libctru's `fontGlyphIndexFromCodePoint` gives it, for the codes that
/// it does not answer with the alternate glyph.
fn libctru_codes(dump: &str) -> Vec<(u32, u16)> {
    let (_, codes) = dump.split_once("#\n").unwrap();
    codes
        .lines()
        .map(|l| {
            let (code, glyph) = l.split_once(' ').unwrap();
            (code.parse().unwrap(), glyph.parse().unwrap())
        })
        .collect()
}

#[test]
fn widths_and_cells_match_libctru() {
    for (name, data, dump) in FILES {
        let font = data.as_bcfnt().unwrap();
        let (glyphs, _) = dump.split_once("#\n").unwrap();
        assert_eq!(
            glyphs.lines().count() as u64,
            font.glyph_capacity(),
            "{name}"
        );
        for line in glyphs.lines() {
            let n: Vec<i32> = line.split(' ').map(|n| n.parse().unwrap()).collect();
            let glyph = n[0] as u16;
            let width = font.char_width(glyph).unwrap();
            // libctru takes the advance as unsigned, so compare as bytes.
            let got = (width.left, width.glyph, width.advance as u8);
            assert_eq!(got, (n[1] as i8, n[2] as u8, n[3] as u8), "{name} {line}");
            let cell = font.glyph_cell(glyph).unwrap();
            assert_eq!(
                (cell.sheet, cell.x, cell.y),
                (n[4] as u32, n[5] as u32, n[6] as u32),
                "{name} {line}"
            );
        }
    }
}

#[test]
fn the_glyph_of_every_code_matches_libctru() {
    for (name, data, dump) in FILES {
        let font = data.as_bcfnt().unwrap();
        let own = libctru_codes(dump);
        for code in 0..=0xFFFF {
            let got = font.glyph_index(code).unwrap();
            match own.iter().find(|(c, _)| *c == code) {
                Some((_, glyph)) => assert_eq!(got, Some(*glyph), "{name} {code:#x}"),
                // libctru gives the alternate glyph for a code that is not in the list: it does not
                // tell that apart from a code mapped to that glyph, and neither does the list.
                None => assert!(
                    got.is_none() || got == font.alternate_glyph(),
                    "{name} {code:#x}"
                ),
            }
        }
        // Codes that do not fit the 16 bits of the file.
        assert_eq!(font.glyph_index(0x1_0000).unwrap(), None);
        assert_eq!(font.glyph_index(u32::MAX).unwrap(), None);
    }
}

#[test]
fn the_characters_of_the_glyphs_match_bcfnt2charset() {
    for (name, data, _) in &FILES {
        let expected = match *name {
            "overlap.bcfnt" => continue,
            "maps.bcfnt" => include_bytes!("../../../../testdata/maps.bcfnt.charset").as_slice(),
            "la4.bcfnt" => include_bytes!("../../../../testdata/la4.bcfnt.charset"),
            _ => include_bytes!("../../../../testdata/rgba8.bcfnt.charset"),
        };
        // UTF-16 with a byte order mark and a line break after 16 characters.
        let units: Vec<u16> = expected[2..]
            .chunks(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .filter(|&u| u != 13 && u != 10)
            .collect();
        let font = data.as_bcfnt().unwrap();
        let mut ordered = vec![0u16; 0x10000];
        for code in 0x20..=0xFFFF_u32 {
            if let Some(glyph) = font.glyph_index(code).unwrap() {
                ordered[glyph as usize] = code as u16;
            }
        }
        // The tool's blanks for glyphs without a code are lost on Linux (it prints them with a wide
        // `printf`), so compare the codes that are there, in the order of their glyphs.
        ordered.retain(|&u| u != 0);
        assert_eq!(ordered, units, "{name}");
    }
}

#[test]
fn fields_are_what_the_script_wrote() {
    // Values that only this crate and the script agree on.
    let font = FILES[0].1.as_bcfnt().unwrap();
    assert_eq!(font.encoding(), Encoding::Unicode);
    assert_eq!((font.height(), font.width(), font.ascent()), (20, 18, 16));
    assert_eq!(font.line_feed(), 20);
    assert_eq!(font.alternate_glyph(), Some(5));
    let CharWidth {
        left,
        glyph,
        advance,
        ..
    } = font.default_width();
    assert_eq!((left, glyph, advance), (1, 9, 10));
    assert_eq!(font.cell_size(), (12, 14));
    assert_eq!((font.baseline(), font.max_char_width()), (11, 12));
    assert_eq!(font.sheet_count(), 4);
    assert_eq!(font.sheet_format(), SheetFormat::A4);
    assert_eq!(font.sheet_size(), (64, 64));
    assert_eq!(font.sheet_grid(), (4, 3));
    assert!(!font.is_compressed());
    assert_eq!(FILES[2].1.as_bcfnt().unwrap().alternate_glyph(), None);
    assert_eq!(
        FILES[2].1.as_bcfnt().unwrap().sheet_format(),
        SheetFormat::La4
    );
    assert_eq!(
        FILES[3].1.as_bcfnt().unwrap().sheet_format(),
        SheetFormat::Rgba8
    );
    assert_eq!(SheetFormat::A4.bits_per_pixel(), 4);
    assert_eq!(SheetFormat::Rgba8.bits_per_pixel(), 32);
}

#[test]
fn sheets_are_slices_of_the_file() {
    let (_, data, _) = FILES[0];
    let font = data.as_bcfnt().unwrap();
    for i in 0..4 {
        let sheet = font.sheet(i).unwrap();
        assert_eq!(sheet.len(), 2048);
        let at = 0x80 + usize::from(i) * 2048;
        assert_eq!(sheet, &data[at..at + 2048]);
    }
    assert_eq!(font.sheet(4), Err(Error::Invalid("no such sheet")));
    assert_eq!(font.glyph_cell(48), Err(Error::Invalid("no such glyph")));
    assert_eq!(
        font.glyph_cell(0xFFFF),
        Err(Error::Invalid("no such glyph"))
    );
}

/// Errors are fine; panics are not.
fn check(data: &[u8]) {
    let Ok(font) = data.as_bcfnt() else { return };
    for sheet in [0, 1, font.sheet_count().wrapping_sub(1)] {
        let _ = font.sheet(sheet);
    }
    for glyph in [0, 1, 7, 100, 0xFFFE, 0xFFFF] {
        let _ = font.char_width(glyph);
        let _ = font.glyph_cell(glyph);
    }
    for code in [0, 0x20, 0x30, 0x41, 0x3042, 0xFFFF, 0x1_0000] {
        let _ = font.glyph_index(code);
    }
}

#[test]
fn damaged_and_cut_files_never_panic() {
    for (name, file, _) in FILES {
        // Cutting inside the sheets only shortens the TGLP block, which is an error too.
        for end in (0..file.len()).step_by(7).chain([file.len() - 1]) {
            assert!(file[..end].as_bcfnt().is_err(), "{name} cut at {end}");
        }
        let mut data = file.to_vec();
        // Every byte of the headers and the blocks after the sheets, and a sample of the sheets.
        let sheets = 0x80..0x80 + 2048;
        for at in (0..data.len()).filter(|at| !sheets.contains(at) || at % 61 == 0) {
            for value in [0, 1, 0x7F, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
                let original = std::mem::replace(&mut data[at], value);
                check(&data);
                data[at] = original;
            }
        }
        for at in (0..data.len() - 3)
            .step_by(4)
            .filter(|at| !sheets.contains(at))
        {
            for value in [0x7FFF_FFFF_u32, u32::MAX, 0x0001_0000] {
                let original: [u8; 4] = data[at..at + 4].try_into().unwrap();
                data[at..at + 4].copy_from_slice(&value.to_le_bytes());
                check(&data);
                data[at..at + 4].copy_from_slice(&original);
            }
        }
    }
}

/// Two extreme words at once: a check on one field can hide what another one does.
#[test]
fn two_extreme_words_at_once_never_panic() {
    for (name, file, _) in FILES {
        // The header, FINF, the start of TGLP, and the blocks after the sheets.
        let end = file.len();
        let tglp_end = usize::try_from(u32::from_le_bytes(file[0x38..0x3C].try_into().unwrap()))
            .unwrap()
            + 0x34;
        let words: Vec<usize> = (0..0x5C)
            .step_by(4)
            .chain((tglp_end..end - 3).step_by(4))
            .collect();
        let mut data = file.to_vec();
        for (i, &a) in words.iter().enumerate() {
            for &b in &words[i + 1..] {
                for value in [0x7FFF_FFFF_u32, u32::MAX] {
                    data[a..a + 4].copy_from_slice(&value.to_le_bytes());
                    data[b..b + 4].copy_from_slice(&value.to_le_bytes());
                    check(&data);
                    data[a..a + 4].copy_from_slice(&file[a..a + 4]);
                    data[b..b + 4].copy_from_slice(&file[b..b + 4]);
                }
            }
        }
        assert_eq!(data, file, "{name}");
    }
}

fn word(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn a_chain_that_loops_is_an_error_and_not_an_endless_loop() {
    let mut data = FILES[0].1.to_vec();
    // The first CMAP points to itself as the next one.
    let first = u32::from_le_bytes(data[MAPS..MAPS + 4].try_into().unwrap());
    word(&mut data, first as usize + 8, first);
    let font = data.as_bcfnt().unwrap();
    // A code the first map does not have, so that the chain is followed.
    assert_eq!(
        font.glyph_index(0x9999),
        Err(Error::Invalid("chain of blocks is too long"))
    );
    let mut data = FILES[0].1.to_vec();
    let first = u32::from_le_bytes(data[WIDTHS..WIDTHS + 4].try_into().unwrap());
    word(&mut data, first as usize + 4, first);
    assert_eq!(
        data.as_bcfnt().unwrap().char_width(1000),
        Err(Error::Invalid("chain of blocks is too long"))
    );
}

#[test]
fn no_blocks_of_a_kind_means_nothing_is_mapped_and_the_default_width() {
    let mut data = FILES[0].1.to_vec();
    word(&mut data, WIDTHS, 0);
    word(&mut data, MAPS, 0);
    let font = data.as_bcfnt().unwrap();
    assert_eq!(font.glyph_index(0x20).unwrap(), None);
    assert_eq!(font.char_width(3).unwrap(), font.default_width());
}

#[test]
fn a_pointer_to_another_kind_of_block_is_bad_magic() {
    let mut data = FILES[0].1.to_vec();
    // The map pointer pointing at the TGLP block.
    word(&mut data, MAPS, 0x3C);
    assert!(matches!(
        data.as_bcfnt().err(),
        Some(Error::BadMagic { .. })
    ));
    word(&mut data, MAPS, 3);
    assert_eq!(data.as_bcfnt().err(), Some(Error::Invalid("block pointer")));
}

#[test]
fn what_is_refused_and_what_is_invalid() {
    let base = FILES[0].1;
    let finf = 0x14 + 8;
    let tglp = 0x3C;
    let mut data = base.to_vec();
    data[finf] = 0;
    assert_eq!(
        data.as_bcfnt().err(),
        Some(Error::Unsupported("glyph fonts"))
    );
    data[finf] = 2;
    assert_eq!(data.as_bcfnt().err(), Some(Error::Invalid("font type")));
    let mut data = base.to_vec();
    data[finf + 7] = 9;
    assert_eq!(data.as_bcfnt().err(), Some(Error::Invalid("encoding")));
    // 0 is UTF-8 in the NintendoWare format; none of the references knows it.
    data[finf + 7] = 0;
    assert_eq!(data.as_bcfnt().unwrap().encoding(), Encoding::Utf8);
    for (code, expected) in [(2, Encoding::ShiftJis), (3, Encoding::Cp1252)] {
        data[finf + 7] = code;
        assert_eq!(data.as_bcfnt().unwrap().encoding(), expected);
    }
    let mut data = base.to_vec();
    data[tglp + 0xA] = 14;
    assert_eq!(data.as_bcfnt().err(), Some(Error::Invalid("sheet format")));
    let mut data = base.to_vec();
    data[tglp + 0xB] = 0x80;
    let font = data.as_bcfnt().unwrap();
    assert!(font.is_compressed());
    assert_eq!(font.sheet(0), Err(Error::Unsupported("compressed sheets")));
    let mut data = base.to_vec();
    word(&mut data, tglp + 4, 100);
    assert_eq!(data.as_bcfnt().err(), Some(Error::Invalid("sheet size")));
    let mut data = base.to_vec();
    data[tglp + 0xC] = 0;
    data[tglp + 0xD] = 0;
    assert_eq!(
        data.as_bcfnt().err(),
        Some(Error::Invalid("empty cell or sheet"))
    );
    // More cells than the sheet has room for, in columns, in rows, and with the border counted:
    // 4 columns of 12 (+1) need 52 pixels, 4 rows of 14 (+1) need 60, and the sheet is 64.
    for (at, value, ok) in [
        (0xC, 0xFFFF_u16, false),
        (0xC, 4, true),
        (0xC, 5, false),
        (0xE, 4, true),
        (0xE, 5, false),
        (0xE, 0xFFFF, false),
    ] {
        let mut data = base.to_vec();
        data[tglp + at..tglp + at + 2].copy_from_slice(&value.to_le_bytes());
        let expected = (!ok).then_some(Error::Invalid("cells do not fit the sheet"));
        assert_eq!(data.as_bcfnt().err(), expected, "{at:#x} = {value}");
    }
    let mut data = base.to_vec();
    data[tglp] = 16; // 4 columns of 17 (+1) do not fit 64 pixels
    data[tglp + 0x10..tglp + 0x12].copy_from_slice(&64u16.to_le_bytes());
    assert_eq!(
        data.as_bcfnt().err(),
        Some(Error::Invalid("cells do not fit the sheet"))
    );
    let mut data = base.to_vec();
    data[4..6].copy_from_slice(&[0xFE, 0xFF]);
    assert_eq!(
        data.as_bcfnt().err(),
        Some(Error::Unsupported("big-endian"))
    );
    data[4..6].copy_from_slice(&[1, 2]);
    assert_eq!(
        data.as_bcfnt().err(),
        Some(Error::Invalid("byte order mark"))
    );
    // A map of a kind that does not exist.
    let mut data = base.to_vec();
    let first = u32::from_le_bytes(data[MAPS..MAPS + 4].try_into().unwrap());
    data[first as usize + 4] = 3;
    assert_eq!(
        data.as_bcfnt().unwrap().glyph_index(0x20),
        Err(Error::Invalid("map method"))
    );
    // The file ends where it says.
    let mut data = base.to_vec();
    data.extend_from_slice(&[0xAA; 50]);
    assert!(data.as_bcfnt().is_ok());
}

#[test]
fn extreme_values_in_several_fields_give_errors_not_overflows() {
    let mut data = FILES[0].1.to_vec();
    // Counts, sizes and pointers of TGLP all at their maximum at once.
    for at in (0x3C..0x54).step_by(2) {
        data[at] = 0xFF;
        data[at + 1] = 0xFF;
    }
    check(&data);
    for glyph in 0..=u16::MAX {
        if let Ok(font) = data.as_bcfnt() {
            let _ = font.glyph_cell(glyph);
            let _ = font.sheet(glyph);
        }
    }
}

/// Glyph 0xFFFF means that there is none, for every kind of map, as in libctru. The three maps of
/// the first file are a direct one (codes 0x20 to 0x2F), a table (0x30 to 0x3F) and a scan.
#[test]
fn a_map_that_gives_the_glyph_0xffff_maps_nothing() {
    let base = FILES[0].1;
    let mut maps = Vec::new();
    let mut at = u32::from_le_bytes(base[MAPS..MAPS + 4].try_into().unwrap()) as usize;
    while at != 0 {
        maps.push(at);
        at = u32::from_le_bytes(base[at + 8..at + 12].try_into().unwrap()) as usize;
    }
    let [direct, table, scan] = maps[..] else {
        panic!("three maps")
    };
    let put = |data: &mut Vec<u8>, at: usize, value: u16| {
        data[at..at + 2].copy_from_slice(&value.to_le_bytes());
    };
    // Direct: the offset makes the first code 0xFFFF, and the next one is past the numbers.
    let mut data = base.to_vec();
    put(&mut data, direct + 12, 0xFFFF);
    let font = data.as_bcfnt().unwrap();
    assert_eq!(font.glyph_index(0x20), Ok(None));
    assert_eq!(font.glyph_index(0x21), Err(Error::Invalid("glyph index")));
    let mut data = base.to_vec();
    put(&mut data, table + 12, 0xFFFF);
    let font = data.as_bcfnt().unwrap();
    assert_eq!(font.glyph_index(0x30), Ok(None));
    assert!(font.glyph_index(0x31).unwrap().is_some());
    let mut data = base.to_vec();
    let code = u16::from_le_bytes([data[scan + 14], data[scan + 15]]);
    put(&mut data, scan + 16, 0xFFFF);
    assert_eq!(data.as_bcfnt().unwrap().glyph_index(code.into()), Ok(None));
}
