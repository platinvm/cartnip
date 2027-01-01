//! `test.nds` was written by ndspy 4.2.0, see `tools/make_fixtures.py`, which also makes ndspy
//! read it back. What ndspy found is in `test.fields` (header fields and overlays, as ndspy's
//! `loadOverlayTable` reads them), `test.files`, `test.paths`, `test.arm9`, `test.arm7` and
//! `test.banner`. ndspy writes the header checksum itself, so the checksum is compared with its
//! CRC-16. ndspy has no banner reader: the titles and icon are compared with what the fixture
//! script put in, not with another implementation. Not tried on real files.

use cartnip_core::{Bytes, Format};
use cartnip_nds::{Banner, Cpu, Language, Nds, NdsExt, Target};

const ROM: &[u8] = include_bytes!("../../../../testdata/test.nds");
const FIELDS: &str = include_str!("../../../../testdata/test.fields");
const FILES: &[u8] = include_bytes!("../../../../testdata/test.files");
const PATHS: &str = include_str!("../../../../testdata/test.paths");
const ARM9: &[u8] = include_bytes!("../../../../testdata/test.arm9");
const ARM7: &[u8] = include_bytes!("../../../../testdata/test.arm7");
const BANNER: &[u8] = include_bytes!("../../../../testdata/test.banner");

fn field(key: &str) -> &'static str {
    FIELDS
        .lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))
        .unwrap()
}

fn number(text: &str) -> u32 {
    match text.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).unwrap(),
        None => text.parse().unwrap(),
    }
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

#[test]
fn header_like_ndspy() {
    let rom = ROM.as_nds().unwrap();
    let h = rom.header();
    assert_eq!(h.title(), field("name").as_bytes());
    assert_eq!(h.game_code(), field("code").as_bytes());
    assert_eq!(h.maker_code(), field("maker").as_bytes());
    assert_eq!(u32::from(h.unit_code()), number(field("unit")));
    assert_eq!(u32::from(h.version()), number(field("version")));
    for (cpu, key) in [(Cpu::Arm9, "arm9"), (Cpu::Arm7, "arm7")] {
        assert_eq!(h.entry_address(cpu), number(field(&format!("{key}_entry"))));
        assert_eq!(h.ram_address(cpu), number(field(&format!("{key}_ram"))));
    }
    assert_eq!(h.checksum(), h.expected_checksum());
    assert_ne!(h.checksum(), 0);
    assert_eq!(h.as_bytes(), &ROM[..0x200]);
    assert!(h.header_size() >= 0x200);
    assert!(h.used_size() as usize <= ROM.len());
    assert!(h.banner_offset() as usize + BANNER.len() <= ROM.len());
    assert_eq!(h.fnt().0 % 0x200, 0);
}

#[test]
fn files_and_programs_like_ndspy() {
    let rom = ROM.as_nds().unwrap();
    let want = lengths(FILES);
    assert_eq!(rom.file_count(), want.len());
    for (id, want) in want.iter().enumerate() {
        assert_eq!(rom.file(id as u16).unwrap(), *want, "file {id}");
    }
    assert!(rom.file(want.len() as u16).is_err());
    assert!(rom.file(u16::MAX).is_err());
    assert_eq!(rom.program(Cpu::Arm9).unwrap(), ARM9);
    assert_eq!(rom.program(Cpu::Arm7).unwrap(), ARM7);
    assert_eq!(rom.into_inner(), ROM);
}

#[test]
fn names_like_ndspy() {
    let rom = ROM.as_nds().unwrap();
    let want: Vec<(String, u16)> = PATHS
        .lines()
        .map(|line| {
            let (id, path) = line.split_once(' ').unwrap();
            (path.to_string(), id.parse().unwrap())
        })
        .collect();
    assert_eq!(rom.names().unwrap().files().unwrap(), want);
    let files = lengths(FILES);
    for (path, id) in &want {
        assert_eq!(
            rom.file_by_path(path).unwrap().unwrap(),
            files[usize::from(*id)],
            "{path}"
        );
    }
    assert_eq!(rom.file_by_path("docs").unwrap(), None);
    assert_eq!(rom.file_by_path("nope").unwrap(), None);
    assert_eq!(
        rom.names().unwrap().find("docs/empty.txt").unwrap(),
        Some(Target::File(5))
    );
    assert_eq!(
        rom.file_by_path("docs/empty.txt").unwrap().unwrap().len(),
        0
    );
}

#[test]
fn overlays_like_ndspy() {
    let rom = ROM.as_nds().unwrap();
    let files = lengths(FILES);
    let found: Vec<_> = rom
        .overlays(Cpu::Arm9)
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let want: Vec<Vec<u32>> = FIELDS
        .lines()
        .filter_map(|l| l.strip_prefix("overlay "))
        .map(|l| l.split(' ').map(number).collect())
        .collect();
    assert_eq!(found.len(), 2);
    assert_eq!(found.len(), want.len());
    for (o, w) in found.iter().zip(&want) {
        assert_eq!(
            [
                o.id,
                o.ram_address,
                o.ram_size,
                o.bss_size,
                o.file_id.into(),
                o.compressed.into()
            ],
            [w[0], w[1], w[2], w[3], w[4], w[5]]
        );
        assert_eq!(rom.file(o.file_id).unwrap(), files[usize::from(o.file_id)]);
    }
    assert_eq!(rom.overlays(Cpu::Arm7).unwrap().count(), 0);
}

#[test]
fn banner_as_the_script_wrote_it() {
    let rom = ROM.as_nds().unwrap();
    let banner = rom.banner().unwrap().unwrap();
    assert_eq!(banner.icon_tiles().unwrap(), &BANNER[0x20..0x220]);
    assert_eq!(banner.icon_palette().unwrap(), &BANNER[0x220..0x240]);
    let title = |l| banner.title(l).unwrap().map(|t| t.collect::<String>());
    assert_eq!(title(Language::Japanese).unwrap(), "日本語");
    assert_eq!(title(Language::English).unwrap(), "English\nTitle");
    assert_eq!(title(Language::French).unwrap(), "Français");
    assert_eq!(title(Language::German).unwrap(), "Deutsch");
    assert_eq!(title(Language::Italian).unwrap(), "Italiano");
    assert_eq!(title(Language::Spanish).unwrap(), "Español");
    assert_eq!(title(Language::Chinese).unwrap(), "中文");
    assert_eq!(title(Language::Korean).unwrap(), "한국어");
}

#[test]
fn older_banners_lack_newer_languages() {
    // The same bytes with an older version number: Chinese arrived with version 2, Korean with 3.
    for (version, chinese, korean) in [(1u16, false, false), (2, true, false), (3, true, true)] {
        let mut banner = BANNER.to_vec();
        banner[..2].copy_from_slice(&version.to_le_bytes());
        let banner = Banner::parse(&banner[..]).unwrap();
        assert!(banner.title_bytes(Language::English).unwrap().is_some());
        assert_eq!(
            banner.title_bytes(Language::Chinese).unwrap().is_some(),
            chinese
        );
        assert_eq!(
            banner.title_bytes(Language::Korean).unwrap().is_some(),
            korean
        );
    }
    let mut banner = BANNER.to_vec();
    banner[..2].copy_from_slice(&9u16.to_le_bytes());
    assert!(Banner::parse(&banner[..]).is_err());
    // Too short for its version.
    assert!(Banner::parse(&BANNER[..0xA3F]).is_err());
}

#[test]
fn other_files_are_rejected() {
    assert!(include_bytes!("../../../../testdata/sprite4.nclr")
        .as_nds()
        .is_err());
    assert!(ROM[..0x1FF].as_nds().is_err());
    assert!([0u8; 0x200].as_nds().is_err());
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    let Ok(rom) = data.as_nds() else { return };
    let h = rom.header();
    let _ = (
        h.title(),
        h.game_code(),
        h.maker_code(),
        h.checksum(),
        h.expected_checksum(),
    );
    assert!(rom.file_count() <= data.len() / 8 + 1);
    for id in (0..rom.file_count().min(300) as u16).chain([u16::MAX]) {
        if let Ok(file) = rom.file(id) {
            assert!(file.len() <= data.len());
        }
    }
    for cpu in [Cpu::Arm9, Cpu::Arm7] {
        if let Ok(p) = rom.program(cpu) {
            assert!(p.len() <= data.len());
        }
        if let Ok(overlays) = rom.overlays(cpu) {
            assert!(overlays.count() <= data.len() / 32 + 1);
        }
    }
    if let Ok(names) = rom.names() {
        let _ = names.files();
        let _ = names.find("docs/readme.txt");
    }
    let _ = rom.file_by_path("sprites.narc");
    if let Ok(Some(banner)) = rom.banner() {
        let _ = (banner.icon_tiles(), banner.icon_palette());
        for l in [
            Language::Japanese,
            Language::English,
            Language::Chinese,
            Language::Korean,
        ] {
            if let Ok(Some(title)) = banner.title(l) {
                assert!(title.count() <= 0x80);
            }
        }
    }
}

/// The ROM is 26 KiB and tries thousands of reads at each damaged byte, so the bytes of files
/// that no table points to are sampled: the header, the tables and the banner get every byte.
#[test]
fn every_byte_damaged_and_every_length_cut() {
    let h = *ROM.as_nds().unwrap().header();
    let mut important: Vec<std::ops::Range<usize>> = Vec::new();
    important.push(0..0x200);
    important.push(h.fnt().0 as usize..(h.fnt().0 + h.fnt().1) as usize);
    important.push(h.fat().0 as usize..(h.fat().0 + h.fat().1) as usize);
    let (ov, len) = h.overlays(Cpu::Arm9);
    important.push(ov as usize..(ov + len) as usize);
    let b = h.banner_offset() as usize;
    important.push(b..b + 0x340);
    let mut at: Vec<usize> = important.into_iter().flatten().collect();
    at.extend((0..ROM.len()).step_by(61));
    for i in at {
        for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, ROM[i] ^ 0x55] {
            let mut damaged = ROM.to_vec();
            damaged[i] = value;
            use_it(&damaged);
        }
    }
    for len in (0..=ROM.len()).step_by(7).chain(ROM.len() - 40..=ROM.len()) {
        use_it(&ROM[..len]);
    }
    for len in 0..=0x210 {
        use_it(&ROM[..len]);
    }
}

#[test]
fn from_disk() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/test.nds");
    let rom: Nds<_> = cartnip_core::open_file(path).unwrap().as_nds().unwrap();
    assert_eq!(
        rom.file_by_path("docs/readme.txt")
            .unwrap()
            .unwrap()
            .read_all()
            .unwrap()[..],
        *b"readme"
    );
}
