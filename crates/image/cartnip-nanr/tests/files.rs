//! The animation files `anims*.nanr` are written by our own fixture script, because no tool writes
//! NANR files. What they mean is read by Nds4j (`CellAnimation`, Java), which wrote the `*.nds4j`
//! dumps next to them: each animation's name, element kind, flags, play mode and loop start, and
//! each frame's duration, cell, translation, rotation and scale. Those dumps are compared here, line
//! by line. Not compared with anything independent: play modes 3 and 4 (Nds4j prints any number),
//! and the marker after each duration, which is not read. Not tried on real files by this test.

use cartnip_core::Error;
use cartnip_nanr::{Element, NanrExt, PlayMode};
use std::fmt::Write;

const FILES: [(&str, &[u8], &str); 3] = [
    (
        "anims",
        include_bytes!("../../../../testdata/anims.nanr"),
        include_str!("../../../../testdata/anims.nanr.nds4j"),
    ),
    (
        "anims_bare",
        include_bytes!("../../../../testdata/anims_bare.nanr"),
        include_str!("../../../../testdata/anims_bare.nanr.nds4j"),
    ),
    (
        "anims_none",
        include_bytes!("../../../../testdata/anims_none.nanr"),
        include_str!("../../../../testdata/anims_none.nanr.nds4j"),
    ),
];

/// Writes a file the way `tools/DumpNanr.java` does.
fn dump(data: &[u8]) -> String {
    let nanr = data.as_nanr().unwrap();
    let mut out = format!("animations {}\n", nanr.len());
    for i in 0..nanr.len() {
        let a = nanr.get(i).unwrap();
        let name = nanr
            .name(i)
            .unwrap()
            .map(|n| n.to_vec())
            .unwrap_or_default();
        let element = match a.element {
            Element::Index => 0,
            Element::Srt => 1,
            Element::Translation => 2,
            _ => unreachable!(),
        };
        let mode = match a.mode {
            PlayMode::Forward => 1,
            PlayMode::ForwardLoop => 2,
            PlayMode::Reverse => 3,
            PlayMode::ReverseLoop => 4,
            _ => unreachable!(),
        };
        writeln!(
            out,
            "anim {i} name {} element {element} flags {} mode {mode} loop {} frames {}",
            String::from_utf8(name).unwrap(),
            a.flags,
            a.loop_start,
            a.len()
        )
        .unwrap();
        for frame in a.frames() {
            let f = frame.unwrap();
            write!(out, " frame duration {} cell {}", f.duration, f.cell).unwrap();
            if let Some((x, y)) = f.translation {
                write!(out, " move {x} {y}").unwrap();
            }
            if let (Some(r), Some((sx, sy))) = (f.rotation, f.scale) {
                write!(out, " turn {r} scale {sx} {sy}").unwrap();
            }
            out.push('\n');
        }
    }
    out
}

#[test]
fn animations_and_frames_like_nds4j() {
    for (name, file, want) in FILES {
        assert_eq!(dump(file), want, "{name}");
    }
}

fn put16(file: &mut [u8], at: usize, value: u16) {
    if at + 2 <= file.len() {
        file[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
}

fn put32(file: &mut [u8], at: usize, value: u32) {
    if at + 4 <= file.len() {
        file[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
}

// Offsets in `anims.nanr`: KNBA at 0x10, its contents at 0x18, the animations at 0x30 (16 bytes each), then
// the frames (8 bytes each).
const KNBA: usize = 0x18;
const ANIMATIONS: usize = 0x30;

#[test]
fn other_files_are_rejected() {
    assert!(include_bytes!("../../../../testdata/cells.ncer")
        .as_nanr()
        .is_err());
    assert!(FILES[0].1[..0x20].as_nanr().is_err());
    let f = FILES[0].1;
    // A count of animations or frames that does not fit, a table before the end of the header.
    for (at, value) in [(0, u16::MAX), (2, u16::MAX)] {
        let mut file = f.to_vec();
        put16(&mut file, KNBA + at, value);
        assert!(file.as_nanr().is_err(), "{at}");
    }
    for at in [4, 8, 12] {
        for value in [0, 0x10, 0x17, 0x8000_0000, u32::MAX] {
            let mut file = f.to_vec();
            put32(&mut file, KNBA + at, value);
            assert!(file.as_nanr().is_err(), "{at} {value:x}");
        }
    }
    // The first section is not KNBA.
    let mut file = f.to_vec();
    file[0x10..0x14].copy_from_slice(b"LBAL");
    assert!(file.as_nanr().is_err());
}

#[test]
fn animations_and_frames_out_of_range_are_errors() {
    let nanr = FILES[0].1.as_nanr().unwrap();
    assert!(nanr.get(nanr.len()).is_err() && nanr.get(usize::MAX).is_err());
    assert!(nanr.name(nanr.len()).is_err() && nanr.name(usize::MAX).is_err());
    assert!(nanr.get(0).unwrap().get(3).is_err());
    assert!(nanr.get(3).unwrap().is_empty() && nanr.get(3).unwrap().get(0).is_err());
    let f = FILES[0].1;
    let bad = |at: usize, value: u32, index: usize| {
        let mut file = f.to_vec();
        put32(&mut file, ANIMATIONS + index * 16 + at, value);
        file
    };
    // An element kind, a play mode and a loop start that do not exist.
    for file in [
        bad(4, 3, 0),
        bad(4, 0x0001_00FF, 0),
        bad(8, 0, 0),
        bad(8, 5, 0),
    ] {
        assert!(file.as_nanr().unwrap().get(0).is_err());
    }
    let mut file = f.to_vec();
    put16(&mut file, ANIMATIONS + 2, 3);
    assert!(file.as_nanr().unwrap().get(0).is_err());
    // A frame offset or count that does not fit the frame table.
    for file in [bad(12, 0x1000, 0), bad(12, u32::MAX, 0)] {
        assert!(file.as_nanr().unwrap().get(0).is_err());
    }
    let mut file = f.to_vec();
    put16(&mut file, ANIMATIONS, u16::MAX);
    assert!(file.as_nanr().unwrap().get(0).is_err());
    // A result outside the pool: the frame is an error, the others are not.
    let frames = ANIMATIONS + 6 * 16;
    let mut file = f.to_vec();
    put32(&mut file, frames + 8, 0x10_0000);
    let nanr = file.as_nanr().unwrap();
    let a = nanr.get(0).unwrap();
    assert!(a.get(0).is_ok() && a.get(1).is_err() && a.get(2).is_ok());
}

#[test]
fn names_end_at_a_zero_and_are_checked() {
    let nanr = FILES[0].1.as_nanr().unwrap();
    assert_eq!(nanr.name(1).unwrap().unwrap(), b"walk");
    assert_eq!(nanr.name(2).unwrap().unwrap().len(), 0);
    assert!(FILES[1].1.as_nanr().unwrap().name(0).unwrap().is_none());
    // Offsets outside the names.
    let labels = FILES[0].1.windows(4).position(|w| w == b"LBAL").unwrap() + 8;
    for value in [0x1000, u32::MAX] {
        let mut file = FILES[0].1.to_vec();
        put32(&mut file, labels + 4, value);
        assert!(file.as_nanr().unwrap().name(1).is_err(), "{value:x}");
    }
    // A label section without room for its offsets.
    let mut file = FILES[0].1.to_vec();
    put32(&mut file, labels - 4, 12);
    assert!(file.as_nanr().is_err());
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    if let Ok(nanr) = data.as_nanr() {
        assert!(!nanr.is_empty() || nanr.get(0).is_err());
        let mut names = 0;
        for i in 0..nanr.len().min(1000) {
            if let Ok(Some(name)) = nanr.name(i) {
                // A name is a piece of the file, as long as the file at most, however many animations
                // point at it.
                assert!(name.len() <= data.len());
                names += name.len();
            }
            if let Ok(a) = nanr.get(i) {
                // Eight bytes each.
                assert!(a.len() * 8 <= data.len());
                for f in a.frames().take(1000) {
                    let _ = f;
                }
            }
        }
        assert!(names <= 1000 * data.len());
        let _ = nanr.get(usize::MAX);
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

/// Every word of the headers, the animation table and the first frames set to extreme values, alone and
/// two at a time (the counts, the three tables and the animation's frame offset and count together).
#[test]
fn extreme_words_alone_and_in_pairs() {
    for (_, file, _) in FILES {
        let words: Vec<usize> = (0x10..0x90.min(file.len())).step_by(2).collect();
        for &a in &words {
            for value in [0u32, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF] {
                let mut damaged = file.to_vec();
                put32(&mut damaged, a, value);
                use_it(&damaged);
            }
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

/// Many animations that point at one long name cost nothing extra: each name is a piece of the file, so
/// the bytes handed out for all of them stay a fixed multiple of the file, and nothing is allocated (the
/// crate is `no_std` without `alloc`).
#[test]
fn many_animations_pointing_at_one_long_name() {
    let count = 2000u16;
    let name_len = 4000usize;
    let mut bank = Vec::new();
    bank.extend_from_slice(&count.to_le_bytes());
    bank.extend_from_slice(&0u16.to_le_bytes());
    let (table, frames) = (0x18u32, 0x18 + 16 * u32::from(count));
    for v in [table, frames, frames] {
        bank.extend_from_slice(&v.to_le_bytes());
    }
    bank.extend_from_slice(&[0; 8]);
    for _ in 0..count {
        bank.extend_from_slice(&[0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
    }
    let mut labels = Vec::new();
    for _ in 0..count {
        labels.extend_from_slice(&0u32.to_le_bytes());
    }
    labels.extend(core::iter::repeat_n(b'n', name_len));
    labels.push(0);
    labels.resize(labels.len().next_multiple_of(4), 0);
    let mut file = b"RNAN".to_vec();
    file.extend_from_slice(&[0xFF, 0xFE, 0, 1]);
    let total = 16 + 8 + bank.len() + 8 + labels.len();
    file.extend_from_slice(&(total as u32).to_le_bytes());
    file.extend_from_slice(&[16, 0, 2, 0]);
    file.extend_from_slice(b"KNBA");
    file.extend_from_slice(&(bank.len() as u32 + 8).to_le_bytes());
    file.extend_from_slice(&bank);
    file.extend_from_slice(b"LBAL");
    file.extend_from_slice(&(labels.len() as u32 + 8).to_le_bytes());
    file.extend_from_slice(&labels);
    let nanr = file.as_nanr().unwrap();
    assert_eq!(nanr.len(), 2000);
    let mut handed_out = 0;
    for i in 0..nanr.len() {
        let name = nanr.name(i).unwrap().unwrap();
        assert_eq!(name.len(), name_len);
        handed_out += name.len();
    }
    // 8 MB of names from a file of 4 KB of name: the names are views, so this costs no memory.
    assert_eq!(handed_out, 2000 * name_len);
    assert!(file.len() < 2 * name_len + 2000 * 24 + 100);
}

#[test]
fn a_cut_file_is_an_error_and_not_certain() {
    use cartnip_core::{Confidence, Probe};
    for (_, file, _) in FILES {
        // KNBA is the first section: it starts at 0x10 and says how long it is.
        let end = 0x10 + u32::from_le_bytes(file[0x14..0x18].try_into().unwrap()) as usize;
        for cut in [end - 1, end - 8, end - 16] {
            let short = &file[..cut];
            assert!(short.as_nanr().is_err(), "cut at {cut}");
            assert_ne!(cartnip_nanr::Nanr::probe(&short), Confidence::Certain);
        }
    }
    assert!(matches!(
        include_bytes!("../../../../testdata/cells.ncer").as_nanr(),
        Err(Error::BadMagic { .. })
    ));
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
    let bank = 0x18 + 16 * count;
    let labels = 4 * count + text.len() as u32;
    let mut data = b"RNAN\xFF\xFE\0\x01".to_vec();
    data.extend((16 + 8 + bank + 8 + labels).to_le_bytes());
    data.extend([16, 0, 2, 0]);
    for word in [
        u32::from_le_bytes(*b"KNBA"),
        bank + 8,
        count,
        0x18,
        bank,
        bank,
        0,
        0,
    ] {
        data.extend(word.to_le_bytes());
    }
    data.resize(data.len() + 16 * count as usize, 0);
    for word in [u32::from_le_bytes(*b"LBAL"), labels + 8] {
        data.extend(word.to_le_bytes());
    }
    data.resize(data.len() + 4 * count as usize, 0);
    data.extend(text);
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
    let list = view.as_nanr().unwrap();
    source.read.set(0);
    for i in 0..COUNT as usize {
        assert_eq!(
            list.name(i).unwrap_err(),
            Error::Unsupported("text is too long")
        );
    }
    // The limit, and a little for the offsets of each.
    assert!(source.read.get() <= u64::from(COUNT) * (0x1000 + 64));
    // One byte less than the limit is a name.
    let data = long_names(1, 4095);
    let view = &data[..];
    let list = view.as_nanr().unwrap();
    let i = 0;
    assert_eq!(list.name(i).unwrap().unwrap().len(), 4095);
}
