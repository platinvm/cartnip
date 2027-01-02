//! The ROMs `gb_*.gb`, `gb_sizes.bin` and `gb_types.bin` are written by RGBDS 1.0.5 `rgbfix`
//! (`tools/make_fixtures.py`): it wrote the logo, both checksums, the cartridge type, the size
//! codes and the fields listed in `gb.fields` and `gb_types.fields`, which are what it was told.
//! A size code of `rgbfix` is compared with the file's length. Not tried on real ROMs by this test.

use cartnip_core::{Confidence, Format, Probe};
use cartnip_gb::{CartridgeType, CgbSupport, Destination, Gb, GbExt, Mapper};

const FIELDS: &str = include_str!("../../../../testdata/gb.fields");
const TYPES: &str = include_str!("../../../../testdata/gb_types.fields");
const TYPES_BIN: &[u8] = include_bytes!("../../../../testdata/gb_types.bin");
const SIZES: &[u8] = include_bytes!("../../../../testdata/gb_sizes.bin");

fn rom(name: &str) -> &'static [u8] {
    match name {
        "gb_plain.gb" => include_bytes!("../../../../testdata/gb_plain.gb"),
        "gb_color.gb" => include_bytes!("../../../../testdata/gb_color.gb"),
        "gb_both.gb" => include_bytes!("../../../../testdata/gb_both.gb"),
        "gb_id.gb" => include_bytes!("../../../../testdata/gb_id.gb"),
        "gb_old.gb" => include_bytes!("../../../../testdata/gb_old.gb"),
        "gb_padded.gb" => include_bytes!("../../../../testdata/gb_padded.gb"),
        "gb_bank4.gb" => include_bytes!("../../../../testdata/gb_bank4.gb"),
        _ => panic!("{name}"),
    }
}

fn roms() -> impl Iterator<Item = (&'static str, &'static [u8], Vec<&'static str>)> {
    FIELDS.lines().map(|line| {
        let w: Vec<_> = line.split(' ').collect();
        (w[0], rom(w[0]), w)
    })
}

#[test]
fn headers_like_rgbfix() {
    assert_eq!(roms().count(), 7);
    for (name, data, w) in roms() {
        let gb = data.as_gb().unwrap();
        let h = gb.header();
        let num = |i: usize| w[i].parse::<u32>().unwrap();
        assert_eq!(data.len(), num(1) as usize, "{name}");
        assert_eq!(
            h.rom_size(),
            Some(data.len() as u32),
            "{name}: rgbfix's size code"
        );
        // The title has the manufacturer code after it if there is one.
        let title = h.title();
        let want = if name == "gb_id.gb" {
            "ELEVENCHARSABCD"
        } else {
            w[2]
        };
        assert_eq!(title, want.as_bytes(), "{name}");
        assert_eq!(h.cgb_flag(), num(3) as u8, "{name}");
        assert_eq!(h.sgb_flag(), num(4) as u8, "{name}");
        assert_eq!(h.cartridge_code(), num(5) as u8, "{name}");
        assert!(h.cartridge_type().is_some());
        assert_eq!(h.ram_size_code(), num(6) as u8, "{name}");
        assert_eq!(
            h.destination(),
            Some([Destination::Japan, Destination::Overseas][num(7) as usize])
        );
        assert_eq!(h.old_licensee(), num(8) as u8, "{name}");
        let new: &[u8] = if w[9] == "-" {
            &[0, 0]
        } else {
            w[9].as_bytes()
        };
        assert_eq!(h.new_licensee(), new, "{name}");
        assert_eq!(h.version(), num(10) as u8, "{name}");
        // Written by rgbfix, and what this crate computes.
        assert!(h.has_logo(), "{name}");
        assert_eq!(h.entry_point(), [0, 0xC3, 0x50, 0x01]);
        assert_eq!(h.checksum(), h.expected_checksum(), "{name}");
        assert_eq!(
            h.global_checksum(),
            gb.expected_global_checksum().unwrap(),
            "{name}"
        );
        assert_eq!(Gb::probe(&data), Confidence::Certain, "{name}");
        assert_eq!(h.as_bytes()[..], data[0x100..0x150]);
    }
    let (_, color, _) = roms().nth(1).unwrap();
    let h = *color.as_gb().unwrap().header();
    assert_eq!(h.cgb_support(), CgbSupport::Only);
    assert!(h.supports_sgb());
    assert_eq!(
        roms()
            .nth(2)
            .unwrap()
            .1
            .as_gb()
            .unwrap()
            .header()
            .cgb_support(),
        CgbSupport::Compatible
    );
    assert!(!roms()
        .next()
        .unwrap()
        .1
        .as_gb()
        .unwrap()
        .header()
        .supports_sgb());
    let (_, id, _) = roms().nth(3).unwrap();
    assert_eq!(id.as_gb().unwrap().header().manufacturer_code(), *b"ABCD");
}

#[test]
fn every_size_code() {
    assert_eq!(SIZES.len(), 9 * 0x150);
    for (code, head) in SIZES.chunks(0x150).enumerate() {
        let gb = head.as_gb().unwrap();
        assert_eq!(gb.header().rom_size_code() as usize, code);
        assert_eq!(gb.header().rom_size(), Some(0x8000 << code));
        assert_eq!(gb.header().checksum(), gb.header().expected_checksum());
    }
}

#[test]
fn every_cartridge_type_of_rgbfix() {
    assert_eq!(TYPES_BIN.len() / 0x150, TYPES.lines().count());
    for (head, line) in TYPES_BIN.chunks(0x150).zip(TYPES.lines()) {
        let w: Vec<_> = line.split(' ').collect();
        let h = *head.as_gb().unwrap().header();
        assert_eq!(h.cartridge_code(), w[1].parse::<u8>().unwrap());
        assert_eq!(h.ram_size_code(), w[2].parse::<u8>().unwrap());
        let t = h.cartridge_type().unwrap_or_else(|| panic!("{}", w[0]));
        assert_eq!(t, CartridgeType::from_code(h.cartridge_code()).unwrap());
        // What each part of rgbfix's name says.
        let name = w[0];
        let has = |part: &str| name.split('+').any(|p| p == part);
        assert_eq!(
            (t.ram, t.battery, t.timer),
            (has("RAM"), has("BATTERY"), has("TIMER")),
            "{name}"
        );
        assert_eq!(
            (t.rumble, t.sensor),
            (has("RUMBLE"), has("SENSOR")),
            "{name}"
        );
        // ROM+RAM and the like are "no mapper"; the others start with the mapper's name.
        let mapper = match name.split('+').next().unwrap() {
            "ROM" => Mapper::None,
            "MBC1" => Mapper::Mbc1,
            "MBC2" => Mapper::Mbc2,
            "MBC3" => Mapper::Mbc3,
            "MBC5" => Mapper::Mbc5,
            "MBC6" => Mapper::Mbc6,
            "MBC7" => Mapper::Mbc7,
            "MMM01" => Mapper::Mmm01,
            "POCKET_CAMERA" => Mapper::PocketCamera,
            "BANDAI_TAMA5" => Mapper::Tama5,
            "HUC3" => Mapper::HuC3,
            "HUC1" => Mapper::HuC1,
            other => panic!("{other}"),
        };
        assert_eq!(t.mapper, mapper, "{name}");
    }
    // Every other code is unknown.
    let known: Vec<u8> = TYPES
        .lines()
        .map(|l| l.split(' ').nth(1).unwrap().parse().unwrap())
        .collect();
    for code in 0..=255u8 {
        assert_eq!(
            CartridgeType::from_code(code).is_some(),
            known.contains(&code),
            "{code:#x}"
        );
    }
}

#[test]
fn every_cut_of_a_header() {
    for (_, data, _) in roms() {
        for cut in 0..0x150 {
            assert!(Gb::parse(&data[..cut]).is_err(), "cut {cut}");
            let probe = Gb::probe(&&data[..cut]);
            assert_eq!(
                probe,
                if cut >= 0x108 {
                    Confidence::Likely
                } else {
                    Confidence::No
                },
                "cut {cut}"
            );
        }
    }
}

#[test]
fn every_damaged_byte_of_a_header() {
    for (name, data, _) in roms() {
        for at in 0x100..0x150 {
            for value in 0..=255u8 {
                if value == data[at] {
                    continue;
                }
                let mut bad = data.to_vec();
                bad[at] = value;
                let gb = bad.as_gb().unwrap();
                let h = gb.header();
                // Touch every field: none may panic.
                let _ = (
                    h.title(),
                    h.cgb_support(),
                    h.rom_size(),
                    h.ram_size(),
                    h.destination(),
                );
                let _ = (h.supports_sgb(), h.cartridge_type());
                let probe = Gb::probe(&&bad[..]);
                match at {
                    0x104..=0x133 => {
                        assert!(!h.has_logo());
                        assert_eq!(h.checksum(), h.expected_checksum());
                        assert_ne!(probe, Confidence::Certain, "{name} {at:#x}");
                    }
                    // A changed byte always changes the header checksum, or its stored value.
                    0x134..=0x14D => {
                        assert_ne!(h.checksum(), h.expected_checksum(), "{name} {at:#x}");
                        assert_ne!(probe, Confidence::Certain, "{name} {at:#x}");
                    }
                    0x14E | 0x14F => {
                        assert_eq!(probe, Confidence::Certain);
                        assert_ne!(h.global_checksum(), gb.expected_global_checksum().unwrap());
                    }
                    _ => assert_eq!(probe, Confidence::Certain, "{name} {at:#x}"),
                }
            }
        }
    }
}

#[test]
fn a_changed_byte_outside_the_header_changes_the_global_checksum() {
    let (_, data, _) = roms().next().unwrap();
    for at in (0..data.len())
        .step_by(97)
        .filter(|&at| !(0x14E..0x150).contains(&at))
    {
        let mut bad = data.to_vec();
        bad[at] ^= 0x5A;
        let gb = bad.as_gb().unwrap();
        assert_ne!(
            gb.header().global_checksum(),
            gb.expected_global_checksum().unwrap(),
            "{at}"
        );
    }
}

/// Every field at an extreme at once, and pseudo-random headers: nothing may panic.
#[test]
fn headers_of_extreme_and_random_values() {
    for fill in [0x00, 0x01, 0x7F, 0x80, 0xC0, 0xFE, 0xFF] {
        let mut data = vec![fill; 0x150];
        // A color flag, a 0x33 licensee and the largest codes together.
        data[0x143] = 0xC0;
        data[0x14B] = 0x33;
        data[0x148] = 0xFF;
        data[0x149] = 0xFF;
        data[0x147] = 0xFF;
        let gb = data.as_gb().unwrap();
        let h = gb.header();
        assert_eq!(h.rom_size(), None);
        assert_eq!(h.ram_size(), None);
        assert_eq!(h.title().len(), if fill == 0 { 0 } else { 15 });
        assert!(h.cartridge_type().is_some());
        assert_ne!(Gb::probe(&&data[..]), Confidence::Certain);
        let _ = gb.expected_global_checksum().unwrap();
    }
    let mut seed = 0x1234_5678u32;
    for _ in 0..20_000 {
        let data: Vec<u8> = (0..0x150)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) as u8
            })
            .collect();
        let gb = data.as_gb().unwrap();
        let h = gb.header();
        let _ = (
            h.title(),
            h.rom_size(),
            h.ram_size(),
            h.cartridge_type(),
            h.destination(),
        );
        let _ = (h.cgb_support(), h.supports_sgb(), h.expected_checksum());
        let _ = gb.expected_global_checksum().unwrap();
        assert_ne!(Gb::probe(&&data[..]), Confidence::Certain);
    }
}
