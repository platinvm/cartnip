//! The ROMs hold nothing but random bytes and the strings of the save libraries, see
//! `tools/fixtures/gba_save.py`; `gba_save.index` says, for each, what the detection of VBA-M's libretro port
//! chose. Not tried on real ROMs in this file (the crate's documentation says what was).

use cartnip_gba_save::{all, detect, has_rtc, libraries, Kind};

const ROMS: &[u8] = include_bytes!("../../../../testdata/gba_save.roms");
const INDEX: &str = include_str!("../../../../testdata/gba_save.index");

/// Lookalikes: VBA-M looks for the name and `_` or `_V`, this crate wants `_V` and three digits.
const LOOSE: &[&str] = &[
    "short_version",
    "letters",
    "name_only",
    "eeprom_name_only",
    "flash_name_only",
    "rtc_no_version",
];

fn vba(kind: Option<Kind>) -> &'static str {
    match kind {
        None => "none",
        Some(Kind::Eeprom) => "eeprom",
        Some(Kind::Sram | Kind::SramFast) => "sram",
        Some(Kind::Flash | Kind::Flash512) => "flash512",
        Some(Kind::Flash1M) => "flash1m",
        Some(_) => unreachable!(),
    }
}

fn rom(name: &str) -> (&'static [u8], Vec<&'static str>) {
    let line = INDEX
        .lines()
        .find(|l| l.starts_with(&format!("{name} ")))
        .unwrap();
    let w: Vec<_> = line.split(' ').collect();
    let (at, len): (usize, usize) = (w[1].parse().unwrap(), w[2].parse().unwrap());
    (&ROMS[at..at + len], w[3..].to_vec())
}

#[test]
fn the_same_kind_as_vba_m() {
    let mut loose = 0;
    for name in INDEX.lines().map(|l| l.split(' ').next().unwrap()) {
        let (rom, said) = rom(name);
        let (kind, rtc) = (detect(rom).map(|l| l.kind), has_rtc(rom));
        if LOOSE.contains(&name) {
            loose += 1;
            assert_eq!((kind, rtc), (None, false), "{name}");
            assert_ne!(
                said,
                ["none", "0"],
                "{name} is there because VBA-M finds something"
            );
        } else {
            assert_eq!(
                (vba(kind), u8::from(rtc).to_string()),
                (said[0], said[1].to_string()),
                "{name}"
            );
        }
    }
    assert_eq!(loose, LOOSE.len());
}

#[test]
fn where_the_strings_are() {
    let found = detect(rom("eeprom_end").0).unwrap();
    assert_eq!(
        (found.kind, found.version, found.offset),
        (Kind::Eeprom, 124, 1024 - 11)
    );
    let found = detect(rom("big").0).unwrap();
    assert_eq!(
        (found.kind, found.version, found.offset),
        (Kind::Flash1M, 103, 0x2FF00)
    );
    assert_eq!(all(rom("two_flash1m").0).len(), 2);
    assert_eq!(detect(rom("two_flash1m").0).unwrap().version, 102);
    assert_eq!(
        detect(rom("sram_sram_fast").0).unwrap().kind,
        Kind::SramFast
    );
    assert_eq!(libraries(rom("flash_flash512").0).count(), 2);
    assert_eq!(
        detect(rom("flash_flash512").0).unwrap().kind,
        Kind::Flash512
    );
    assert!(has_rtc(rom("rtc_end").0));
    assert_eq!(detect(rom("rtc").0), None);
}

/// Every byte of a ROM with a library set to six values, and every length cut: a result, never a panic.
#[test]
fn damaged_and_cut() {
    let rom = b"....FLASH1M_V103....SIIRTC_V001..";
    for i in 0..rom.len() {
        for v in [0, b'_', b'V', b'0', 0xFF, rom[i] ^ 0x20] {
            let mut q = rom.to_vec();
            q[i] = v;
            let _ = (detect(&q), has_rtc(&q), all(&q));
        }
    }
    for n in 0..rom.len() {
        assert_eq!(detect(&rom[..n]).is_some(), n >= 4 + 12, "{n}");
    }
    assert!(detect(b"").is_none() && !has_rtc(b""));
}

#[test]
fn sizes() {
    for kind in [
        Kind::Eeprom,
        Kind::Sram,
        Kind::SramFast,
        Kind::Flash,
        Kind::Flash512,
        Kind::Flash1M,
    ] {
        assert!(!kind.library().is_empty());
        for &size in kind.sizes() {
            assert!(Kind::of_size(size).contains(&kind), "{kind:?} {size}");
        }
    }
    assert_eq!(Kind::of_size(0x8000), [Kind::Sram, Kind::SramFast]);
    assert!(Kind::of_size(0).is_empty() && Kind::of_size(0x18000).is_empty());
}
