//! The headers in `gba_headers.bin` were written by gbafix from devkitPro/gba-tools (commit
//! 054d507), which sets the fixed byte and the checksum, see `tools/make_fixtures.py`; the game
//! code, title and so on in `gba_headers.fields` are what was given to it. `gba.gba` is a ROM
//! put together by the same script: its pointers and compressed blocks are where the script
//! put them, and the blocks decompress to files that ndspy and the writers of the script made.
//! Not tried on real ROMs.

use cartnip_core::{Confidence, Format, Probe, Source};
use cartnip_gba::{Gba, GbaExt, ROM_BASE};

const HEADERS: &[u8] = include_bytes!("../../../../testdata/gba_headers.bin");
const FIELDS: &[u8] = include_bytes!("../../../../testdata/gba_headers.fields");
const ROM: &[u8] = include_bytes!("../../../../testdata/gba.gba");
const LAYOUT: &str = include_str!("../../../../testdata/gba.layout");

fn plain(name: &str) -> &'static [u8] {
    match name {
        "plain.bin" => include_bytes!("../../../../testdata/plain.bin"),
        "small.bin" => include_bytes!("../../../../testdata/small.bin"),
        "runs.bin" => include_bytes!("../../../../testdata/runs.bin"),
        _ => panic!("{name}"),
    }
}

/// Offset, pointer and the plain data of each block.
fn layout() -> Vec<(u64, u32, &'static [u8])> {
    LAYOUT
        .lines()
        .map(|line| {
            let mut w = line.split(' ');
            let offset = u64::from_str_radix(w.next().unwrap(), 16).unwrap();
            let pointer = u32::from_str_radix(w.next().unwrap(), 16).unwrap();
            (offset, pointer, plain(w.next().unwrap()))
        })
        .collect()
}

#[test]
fn headers_like_gbafix() {
    assert_eq!(HEADERS.len() / 0xC0, FIELDS.len() / 20);
    for (raw, want) in HEADERS.chunks(0xC0).zip(FIELDS.chunks(20)) {
        let gba = raw.as_gba().unwrap();
        let h = gba.header();
        assert_eq!(h.title(), want[..12].split(|&b| b == 0).next().unwrap());
        assert_eq!(h.game_code(), want[12..16]);
        assert_eq!(h.maker_code(), want[16..18]);
        assert_eq!(h.version(), want[18]);
        assert_eq!(h.checksum(), want[19]);
        assert_eq!(h.expected_checksum(), want[19]);
        assert_eq!(h.as_bytes()[..], *raw);
        assert_eq!(Gba::probe(&raw), Confidence::Certain);
    }
}

#[test]
fn every_damaged_byte_and_cut_of_a_header() {
    for raw in HEADERS.chunks(0xC0) {
        for cut in 0..0xC0 {
            assert!(Gba::parse(&raw[..cut]).is_err(), "cut {cut}");
            assert_eq!(Gba::probe(&&raw[..cut]), Confidence::No);
        }
        for at in 0..0xC0 {
            for flip in [0x01, 0x80, 0xFF] {
                let mut bad = raw.to_vec();
                bad[at] ^= flip;
                let ok = Gba::probe(&&bad[..]) == Confidence::Certain;
                // Only the logo, the reserved bytes at the end and the fields the checksum
                // does not cover can change without the header being refused.
                let covered = (0xA0..0xBE).contains(&at);
                assert_eq!(ok, !covered, "byte {at:#x}, flip {flip:#x}");
                if at == 0xB2 {
                    assert!(Gba::parse(&bad[..]).is_err());
                } else {
                    assert!(Gba::parse(&bad[..]).is_ok());
                }
            }
        }
    }
}

#[test]
fn pointers_and_blocks_where_the_script_put_them() {
    let gba = ROM.as_gba().unwrap();
    let layout = layout();
    assert_eq!(layout.len(), 4);

    // Three mirrors of the cartridge lead to the same bytes.
    let found: Vec<(u64, u32)> = gba.find_pointers().unwrap().collect();
    let want: Vec<(u64, u32)> = layout
        .iter()
        .enumerate()
        .map(|(i, l)| (0xC0 + i as u64 * 4, l.1))
        .collect();
    assert_eq!(found, want);

    let blocks: Vec<_> = gba.find_compressed(1024).unwrap().collect();
    assert_eq!(blocks.len(), layout.len());
    for (i, (offset, pointer, plain)) in layout.iter().enumerate() {
        assert_eq!(
            gba.follow(0xC0 + i as u64 * 4).unwrap().as_ptr(),
            ROM[*offset as usize..].as_ptr()
        );
        assert_eq!(
            gba.resolve(*pointer).unwrap().size(),
            ROM.len() as u64 - offset
        );
        let (at, info) = blocks[i];
        assert_eq!(at, *offset);
        assert_eq!(info.decompressed_size, plain.len());
        let block = gba.resolve(*pointer).unwrap();
        assert!(cartnip_cx::decompress(block).unwrap() == *plain);
        // The bytes between the block and the next one are zero.
        assert!(ROM[*offset as usize + info.compressed_size..]
            .iter()
            .take(8)
            .all(|&b| b == 0));
    }

    // Too small to be interesting, and the same blocks but nothing else above their size.
    assert_eq!(gba.find_compressed(1 << 20).unwrap().count(), 0);
    assert_eq!(gba.find_compressed(usize::MAX).unwrap().count(), 0);

    // Words that lead nowhere.
    assert!(gba.follow(0xC0 + 16).is_err()); // work RAM
    assert!(gba.follow(0xC0 + 20).is_err()); // the end of the ROM
    assert!(gba.follow(0xC0 + 24).is_err()); // SRAM
    assert!(gba.follow(0xC0 + 28).is_err()); // past the end
    assert!(gba.follow(ROM.len() as u64).is_err());
    assert!(gba.follow(u64::MAX).is_err());
}

/// The other three mirrors (0x09, 0x0B and 0x0D) start 16 MiB into the cartridge, so they
/// only lead somewhere in a ROM bigger than that.
#[test]
fn every_mirror_of_a_large_rom() {
    let mut rom = vec![0u8; (16 << 20) + 0x100];
    rom[0xB2] = 0x96;
    rom[0x100] = 1;
    rom[(16 << 20) + 0x10] = 2;
    let gba = (&rom[..]).as_gba().unwrap();
    for region in [0x08, 0x0A, 0x0C] {
        let at = gba.resolve(region << 24 | 0x100).unwrap();
        assert_eq!(at.size(), rom.len() as u64 - 0x100);
        assert_eq!(at[0], 1);
        assert!(gba.resolve(region << 24 | 0x0100_0100).is_err());
        assert_eq!(gba.resolve(region << 24 | 0x0100_0000).unwrap()[0x10], 2);
    }
    for region in [0x09, 0x0B, 0x0D] {
        assert_eq!(gba.resolve(region << 24 | 0x10).unwrap()[0], 2);
        assert!(gba.resolve(region << 24 | 0x100).is_err());
    }
    for region in [0x00, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x0E, 0x0F, 0xFF] {
        assert!(gba.resolve(region << 24).is_err(), "region {region:#x}");
        assert!(gba.resolve(region << 24 | 0x100).is_err());
    }
    assert_eq!(ROM_BASE, 0x0800_0000);
}

/// Damaging any byte, or cutting the ROM anywhere, must not panic, and what is found must be
/// inside the ROM. The blocks that are damaged may or may not be found.
#[test]
fn damaged_rom_never_panics() {
    fn check(rom: &[u8]) {
        let Ok(gba) = rom.as_gba() else { return };
        for (at, word) in gba.find_pointers().unwrap() {
            assert!(at + 4 <= rom.len() as u64);
            assert!(gba.resolve(word).is_ok());
        }
        let mut last_end = 0;
        for (at, info) in gba.find_compressed(16).unwrap() {
            assert!(at % 4 == 0 && at >= 0xC0 && at >= last_end);
            assert!(at as usize + info.compressed_size <= rom.len());
            last_end = at + info.compressed_size as u64;
        }
    }
    for cut in (0..=ROM.len()).step_by(61).chain(ROM.len() - 3..=ROM.len()) {
        check(&ROM[..cut]);
    }
    let mut bad = ROM.to_vec();
    // Every byte of the header and the first blocks, then one in 13 (big files are sampled).
    for at in (0..ROM.len()).filter(|&at| at < 0x200 || at % 13 == 0) {
        for value in [0x00, 0xFF, ROM[at] ^ 0x5A] {
            bad[at] = value;
            check(&bad);
        }
        bad[at] = ROM[at];
    }
}
