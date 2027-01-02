//! `textures.nsbtx` was written by ndspy 4.2.0, which also read it back: `textures.info` has the
//! names, formats and sizes of the textures it found, and the names of the palettes. The header,
//! block list and both dictionaries of that file are read here and compared. The entry sizes (8
//! bytes for textures, 4 for palettes) are not compared with anything, only the names and the
//! fields ndspy returned. The fixed-point conversions are checked with values worked out by hand.
//! Not tried on real files.

use cartnip_nitro3d::{fx16, fx32, Dictionary, Nitro3d};

const FILE: &[u8] = include_bytes!("../../../../testdata/textures.nsbtx");
const INFO: &str = include_str!("../../../../testdata/textures.info");

fn names(prefix: bool) -> Vec<&'static str> {
    INFO.lines()
        .filter(|l| l.starts_with("palette ") == prefix)
        .map(|l| {
            l.strip_prefix("palette ")
                .unwrap_or(l)
                .split(' ')
                .next()
                .unwrap()
        })
        .collect()
}

#[test]
fn blocks_and_dictionaries_like_ndspy() {
    let file = Nitro3d::parse(FILE, b"BTX0").unwrap();
    let blocks: Vec<_> = file.blocks().map(|b| b.unwrap()).collect();
    assert_eq!(blocks.len(), 1);
    assert_eq!(&blocks[0].magic, b"TEX0");
    let tex0 = file.find(b"TEX0").unwrap().unwrap();
    assert_eq!(tex0, blocks[0].data);
    assert_eq!(
        tex0.len() as u32,
        u32::from_le_bytes(tex0[4..8].try_into().unwrap())
    );
    assert!(file.find(b"MDL0").unwrap().is_none());

    // Where the dictionaries of a TEX0 block are: 0x0E and 0x34.
    let textures =
        Dictionary::new(&tex0, u16::from_le_bytes([tex0[0x0E], tex0[0x0F]]).into()).unwrap();
    let palettes = Dictionary::new(
        &tex0,
        u32::from_le_bytes(tex0[0x34..0x38].try_into().unwrap()).into(),
    )
    .unwrap();
    let (want_t, want_p) = (names(false), names(true));
    assert_eq!(
        (textures.len(), palettes.len()),
        (want_t.len(), want_p.len())
    );
    assert!(!textures.is_empty());
    for (i, (name, entry)) in textures.iter().map(|e| e.unwrap()).enumerate() {
        assert_eq!(name.to_str(), Some(want_t[i]));
        assert_eq!(entry.len(), 8);
        assert_eq!(textures.find(want_t[i].as_bytes()).unwrap(), Some(i));
        // The format number ndspy read is in bits 26 to 28 of the first word.
        let format: u32 = INFO
            .lines()
            .nth(i)
            .unwrap()
            .split(' ')
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            u32::from_le_bytes(entry[..4].try_into().unwrap()) >> 26 & 7,
            format
        );
    }
    for (i, (name, entry)) in palettes.iter().map(|e| e.unwrap()).enumerate() {
        assert_eq!(name.to_str(), Some(want_p[i]));
        assert_eq!(entry.len(), 4);
    }
    assert_eq!(textures.find(b"nope").unwrap(), None);
    assert_eq!(textures.find(b"glass").unwrap(), None); // a palette's name
    assert!(textures.get(textures.len()).is_err());
    assert!(textures.name(textures.len()).is_err());
    assert!(textures.name(usize::MAX).is_err());
}

#[test]
fn other_files_are_rejected() {
    assert!(Nitro3d::parse(FILE, b"BMD0").is_err());
    assert!(Nitro3d::parse(&FILE[..10], b"BTX0").is_err());
    assert!(Nitro3d::parse(
        &include_bytes!("../../../../testdata/sprite4.nclr")[..],
        b"BTX0"
    )
    .is_err());
}

#[test]
fn fixed_point() {
    assert_eq!(fx32(0x0000_1000), 1.0);
    assert_eq!(fx32(0xFFFF_F000), -1.0);
    assert_eq!(fx32(0x8000_0000), -524_288.0);
    assert_eq!(fx32(0x7FFF_FFFF), 524_287.999_756_8_f32);
    assert_eq!(fx16(0x0800), 0.5);
    assert_eq!(fx16(0x8000), -8.0);
    assert_eq!(fx16(0xFFFF), -1.0 / 4096.0);
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    let Ok(file) = Nitro3d::parse(data, b"BTX0") else {
        return;
    };
    for block in file.blocks() {
        let Ok(block) = block else { continue };
        assert!(block.data.len() <= data.len());
        // Whatever the block is, try it as a TEX0 block: its dictionaries are where damage shows.
        for at in [0x0Eu64, 0x34, 0, 1, 7, u64::MAX] {
            let at = if at == 0x0E || at == 0x34 {
                let raw = block.data.get(at as usize..at as usize + 2);
                raw.map_or(0, |r| u64::from(u16::from_le_bytes([r[0], r[1]])))
            } else {
                at
            };
            let Ok(dictionary) = Dictionary::new(&block.data, at) else {
                continue;
            };
            assert!(dictionary.len() <= 255);
            for i in (0..dictionary.len()).chain([255, 256, usize::MAX]) {
                let entry = dictionary.get(i);
                let name = dictionary.name(i);
                assert_eq!(entry.is_ok(), i < dictionary.len());
                assert_eq!(name.is_ok(), i < dictionary.len());
                if let Ok(name) = name {
                    let _ = (name.to_str(), format!("{name:?}"));
                    assert!(dictionary.find(name.as_bytes()).unwrap().is_some());
                }
            }
        }
    }
    let _ = file.find(b"TEX0");
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for i in 0..FILE.len() {
        for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, FILE[i] ^ 0x55] {
            let mut damaged = FILE.to_vec();
            damaged[i] = value;
            use_it(&damaged);
        }
    }
    for len in 0..=FILE.len() {
        use_it(&FILE[..len]);
    }
}
