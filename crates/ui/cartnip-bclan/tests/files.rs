//! The expected lines come from the CLAN reader of Switch-Toolbox, see `tools/fixtures/bclan.py`.

use cartnip_bclan::{Bclan, BclanExt, CurveType, KeyFrame, Target};
use cartnip_core::{Bytes, Error, Result};
use std::fmt::Write;

const LAYOUT: &[u8] = include_bytes!("../../../../testdata/layout.bclan");
const MINIMAL: &[u8] = include_bytes!("../../../../testdata/minimal.bclan");
const ANIMATION_ONLY: &[u8] = include_bytes!("../../../../testdata/animation_only.bclan");
const FILES: [(&[u8], &str); 3] = [
    (
        LAYOUT,
        include_str!("../../../../testdata/layout.bclan.toolbox"),
    ),
    (
        MINIMAL,
        include_str!("../../../../testdata/minimal.bclan.toolbox"),
    ),
    (
        ANIMATION_ONLY,
        include_str!("../../../../testdata/animation_only.bclan.toolbox"),
    ),
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn bits(x: f32) -> String {
    format!("{:08x}", x.to_bits())
}

/// The lines of Switch-Toolbox's reader, from this crate's. It does not print the bytes between the fields of a
/// `pat1` and its name, which this crate does not give (the expected text is filtered the same way).
fn dump(data: &[u8]) -> Result<String> {
    let file = data.as_bclan()?;
    let mut o = String::new();
    let _ = writeln!(o, "version {:08x}", file.version());
    for s in file.sections() {
        if &s.kind != b"pat1" && &s.kind != b"pai1" {
            let _ = writeln!(
                o,
                "other {} {} {}",
                String::from_utf8_lossy(&s.kind),
                s.body.len() + 8,
                s.body.len()
            );
        }
    }
    // A file without the section gets what the reader starts with.
    match file.pattern()? {
        Some(p) => {
            let _ = writeln!(
                o,
                "pat1 order {} groups {} start {} end {} child {} name {}",
                p.order(),
                p.group_count(),
                p.start(),
                p.end(),
                u8::from(p.child_binding()),
                hex(&p.name()?.read_all()?)
            );
            for i in 0..usize::from(p.group_count()) {
                let _ = writeln!(o, "group {i} {}", hex(p.group(i)?.as_bytes()));
            }
        }
        None => o.push_str("pat1 order 2 groups 0 start 0 end 0 child 0 name \n"),
    }
    let Some(a) = file.animation()? else {
        o.push_str("pai1 frames 0 loop 0 textures 0 entries 0\n");
        return Ok(o);
    };
    let _ = writeln!(
        o,
        "pai1 frames {} loop {} textures {} entries {}",
        a.frames(),
        u8::from(a.looped()),
        a.texture_count(),
        a.len()
    );
    for i in 0..usize::from(a.texture_count()) {
        let _ = writeln!(o, "texture {i} {}", hex(&a.texture(i)?.read_all()?));
    }
    for i in 0..a.len() {
        let e = a.entry(i)?;
        let _ = writeln!(
            o,
            "entry {i} name {} target {} tags {}",
            hex(e.name().as_bytes()),
            e.target() as u8,
            e.len()
        );
        for j in 0..e.len() {
            let t = e.tag(j)?;
            let _ = writeln!(o, " tag {j} {} curves {}", hex(&t.kind()), t.len());
            for k in 0..t.len() {
                let c = t.curve(k)?;
                let _ = writeln!(
                    o,
                    "  curve {k} index {} target {} type {} keys {}",
                    c.index(),
                    c.target(),
                    c.curve_type() as u8,
                    c.len()
                );
                for m in 0..c.len() {
                    // The reader takes the value of a step as a signed number.
                    let (frame, value, slope) = match c.key_frame(m)? {
                        KeyFrame::Step { frame, value } => (frame, f32::from(value as i16), 0.0),
                        KeyFrame::Hermite {
                            frame,
                            value,
                            slope,
                        } => (frame, value, slope),
                        _ => panic!("a kind of key frame that the reader does not have"),
                    };
                    let _ = writeln!(
                        o,
                        "   key {m} frame {} value {} slope {}",
                        bits(frame),
                        bits(value),
                        bits(slope)
                    );
                }
            }
        }
    }
    Ok(o)
}

fn expected(text: &str) -> String {
    text.lines()
        .filter(|l| !l.starts_with("pat1 between"))
        .map(|l| format!("{l}\n"))
        .collect()
}

#[test]
fn everything_matches_the_reader_of_switch_toolbox() {
    for (data, text) in FILES {
        assert_eq!(dump(data).unwrap(), expected(text));
    }
}

#[test]
fn the_fields_and_their_types() {
    let file = LAYOUT.as_bclan().unwrap();
    assert_eq!(file.version(), 0x0202_0000);
    let kinds: Vec<_> = file.sections().map(|s| s.kind).collect();
    assert_eq!(kinds, [*b"pat1", *b"pai1", *b"usd1"]);
    let pattern = file.pattern().unwrap().unwrap();
    assert_eq!(pattern.name().unwrap(), b"Open");
    assert!(pattern.child_binding());
    assert_eq!(pattern.group(1).unwrap().as_bytes(), b"G_Sub");
    assert_eq!(pattern.group(2), Err(Error::Invalid("no such group")));
    let animation = file.animation().unwrap().unwrap();
    assert!(animation.looped());
    assert_eq!(animation.texture(1).unwrap(), b"tex_b.bclim");
    assert_eq!(animation.texture(2), Err(Error::Invalid("no such texture")));
    assert_eq!(
        animation.entry(4).err(),
        Some(Error::Invalid("no such entry"))
    );
    let window = animation.entry(0).unwrap();
    assert_eq!(window.target(), Target::Pane);
    assert_eq!(window.name().as_bytes(), b"P_Window");
    let position = window.tag(0).unwrap();
    assert_eq!(&position.kind(), b"CLPA");
    let x = position.curve(0).unwrap();
    assert_eq!(x.curve_type(), CurveType::Hermite);
    assert_eq!(
        x.key_frame(1).unwrap(),
        KeyFrame::Hermite {
            frame: 10.0,
            value: 25.5,
            slope: -0.25
        }
    );
    assert_eq!(x.key_frame(1).unwrap().frame(), 10.0);
    let step = position.curve(2).unwrap();
    assert_eq!(step.curve_type(), CurveType::Step);
    assert_eq!(
        step.key_frame(1).unwrap(),
        KeyFrame::Step {
            frame: 15.0,
            value: 0xFFFF
        }
    );
    assert_eq!(position.curve(3).unwrap().index(), 1);
    assert_eq!(position.curve(3).unwrap().curve_type(), CurveType::Constant);
    assert_eq!(x.key_frame(3), Err(Error::Invalid("no such key frame")));
    assert_eq!(animation.entry(1).unwrap().target(), Target::Material);
    assert!(animation.entry(2).unwrap().is_empty());
    assert!(animation.entry(3).unwrap().tag(0).unwrap().is_empty());
}

/// Every getter, a bounded number of items of each list, so that lists made huge by damage cost nothing.
fn walk(data: &[u8]) {
    let Ok(file) = data.as_bclan() else { return };
    let _ = file.sections().count();
    if let Ok(Some(p)) = file.pattern() {
        let _ = p.name().and_then(|n| n.read_all().map(|_| ()));
        for i in 0..usize::from(p.group_count()).min(64) {
            let _ = p.group(i);
        }
        let _ = (p.order(), p.start(), p.end(), p.child_binding());
    }
    let Ok(Some(a)) = file.animation() else {
        return;
    };
    let _ = (a.frames(), a.looped());
    for i in 0..usize::from(a.texture_count()).min(64) {
        let _ = a.texture(i);
    }
    for i in 0..a.len().min(64) {
        let Ok(e) = a.entry(i) else { continue };
        let _ = (e.name(), e.target());
        for j in 0..e.len().min(64) {
            let Ok(t) = e.tag(j) else { continue };
            let _ = t.kind();
            for k in 0..t.len().min(64) {
                let Ok(c) = t.curve(k) else { continue };
                let _ = (c.index(), c.target(), c.curve_type());
                for m in 0..c.len().min(64) {
                    let _ = c.key_frame(m);
                }
            }
        }
    }
}

#[test]
fn damaged_and_cut_files_never_panic() {
    for (file, _) in FILES {
        for end in 0..file.len() {
            assert!(file[..end].as_bclan().is_err(), "cut at {end}");
        }
        let mut data = file.to_vec();
        for at in 0..data.len() {
            for value in [0, 1, 0x7F, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
                let original = std::mem::replace(&mut data[at], value);
                walk(&data);
                data[at] = original;
            }
        }
        for at in (0..data.len() - 3).step_by(4) {
            for value in [0x7FFF_FFFF_u32, u32::MAX, 0x0001_0000] {
                let original: [u8; 4] = data[at..at + 4].try_into().unwrap();
                data[at..at + 4].copy_from_slice(&value.to_le_bytes());
                walk(&data);
                data[at..at + 4].copy_from_slice(&original);
            }
        }
    }
}

/// Two extreme words at once: a check on one field can hide what another one does.
#[test]
fn two_extreme_words_at_once_never_panic() {
    for (file, _) in FILES {
        let words: Vec<usize> = (0..file.len().min(0x1C0) - 3).step_by(4).collect();
        let mut data = file.to_vec();
        for (i, &a) in words.iter().enumerate() {
            for &b in &words[i + 1..] {
                for value in [0x7FFF_FFFF_u32, u32::MAX] {
                    data[a..a + 4].copy_from_slice(&value.to_le_bytes());
                    data[b..b + 4].copy_from_slice(&value.to_le_bytes());
                    walk(&data);
                    data[a..a + 4].copy_from_slice(&file[a..a + 4]);
                    data[b..b + 4].copy_from_slice(&file[b..b + 4]);
                }
            }
        }
    }
}

fn word(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn at_u32(data: &[u8], at: usize) -> usize {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize
}

/// Where the section of a kind starts.
fn section(data: &[u8], kind: &[u8; 4]) -> usize {
    let mut at = 0x14;
    while at < data.len() {
        if &data[at..at + 4] == kind {
            return at;
        }
        at += at_u32(data, at + 4);
    }
    panic!("no such section");
}

/// Where the `i`th entry, and in it the first tag and in that the first curve, start.
fn entry(data: &[u8], i: usize) -> usize {
    let pai = section(data, b"pai1");
    pai + at_u32(data, pai + at_u32(data, pai + 0x10) + 4 * i)
}

fn tag(data: &[u8]) -> usize {
    let e = entry(data, 0);
    e + at_u32(data, e + 0x18)
}

fn curve(data: &[u8]) -> usize {
    let t = tag(data);
    t + at_u32(data, t + 8)
}

#[test]
fn what_is_refused_and_what_is_invalid() {
    let mut data = LAYOUT.to_vec();
    data[4..6].copy_from_slice(&[0xFE, 0xFF]);
    assert_eq!(
        data.as_bclan().err(),
        Some(Error::Unsupported("big-endian"))
    );
    data[4..6].copy_from_slice(&[1, 2]);
    assert_eq!(
        data.as_bclan().err(),
        Some(Error::Invalid("byte order mark"))
    );
    let mut data = LAYOUT.to_vec();
    data[6] = 0x10;
    assert_eq!(data.as_bclan().err(), Some(Error::Invalid("header size")));
    let mut data = LAYOUT.to_vec();
    data[0] = b'X';
    assert!(matches!(data.as_bclan(), Err(Error::BadMagic { .. })));
    // A section that is too small, and two of the same kind.
    let mut data = LAYOUT.to_vec();
    word(&mut data, 0x18, 4);
    assert_eq!(data.as_bclan().err(), Some(Error::Invalid("section size")));
    let mut data = LAYOUT.to_vec();
    let usd = section(&data, b"usd1");
    data[usd..usd + 4].copy_from_slice(b"pat1");
    assert_eq!(
        data.as_bclan().err(),
        Some(Error::Invalid("section given twice"))
    );

    // Things inside the sections.
    let pat = section(LAYOUT, b"pat1");
    let mut data = LAYOUT.to_vec();
    word(&mut data, pat + 0xC, 0x10);
    assert_eq!(
        data.as_bclan().unwrap().pattern().err(),
        Some(Error::Invalid("name offset"))
    );
    let mut data = LAYOUT.to_vec();
    word(&mut data, pat + 0x10, 0x1000);
    assert!(data.as_bclan().unwrap().pattern().is_err());
    // A name that runs to the end of the section without its zero.
    let mut data = LAYOUT.to_vec();
    let size = at_u32(&data, pat + 4);
    for b in &mut data[pat + 0x1C..pat + size] {
        *b = b'a';
    }
    let file = data.as_bclan().unwrap();
    assert_eq!(
        file.pattern().unwrap().unwrap().name().err(),
        Some(Error::Invalid("name has no end"))
    );

    let mut data = LAYOUT.to_vec();
    let e = entry(&data, 0);
    data[e + 0x15] = 2;
    assert_eq!(
        data.as_bclan()
            .unwrap()
            .animation()
            .unwrap()
            .unwrap()
            .entry(0)
            .err(),
        Some(Error::Unsupported("entry for user data"))
    );
    data[e + 0x15] = 3;
    assert_eq!(
        data.as_bclan()
            .unwrap()
            .animation()
            .unwrap()
            .unwrap()
            .entry(0)
            .err(),
        Some(Error::Invalid("entry target"))
    );
    let mut data = LAYOUT.to_vec();
    let c = curve(&data);
    data[c + 2] = 3;
    let animation = data.as_bclan().unwrap().animation().unwrap().unwrap();
    assert_eq!(
        animation.entry(0).unwrap().tag(0).unwrap().curve(0).err(),
        Some(Error::Invalid("curve type"))
    );
    // Key frames that leave the section.
    let mut data = LAYOUT.to_vec();
    word(&mut data, c + 8, 0x100_0000);
    let animation = data.as_bclan().unwrap().animation().unwrap().unwrap();
    assert!(animation
        .entry(0)
        .unwrap()
        .tag(0)
        .unwrap()
        .curve(0)
        .is_err());
    // More entries than the table can hold.
    let mut data = LAYOUT.to_vec();
    let pai = section(&data, b"pai1");
    data[pai + 0xE..pai + 0x10].copy_from_slice(&0xFFFF_u16.to_le_bytes());
    assert!(data.as_bclan().unwrap().animation().is_err());
}

#[test]
fn the_probe_follows_the_rule() {
    use cartnip_core::{Confidence, Probe};
    assert_eq!(Bclan::probe(&LAYOUT), Confidence::Certain);
    assert_eq!(Bclan::probe(&&LAYOUT[..100]), Confidence::Likely);
    assert_eq!(Bclan::probe(&&b"NOPE"[..]), Confidence::No);
}

/// Names that never end are found without reading the rest of the section again for each one.
#[test]
fn names_without_an_end_are_errors_for_every_index() {
    let mut data = LAYOUT.to_vec();
    let pai = section(&data, b"pai1");
    let size = at_u32(&data, pai + 4);
    // Every byte after the fields and the offsets of the textures is not zero.
    for b in &mut data[pai + 0x1C..pai + size] {
        *b = b'a';
    }
    data[pai + 0xC..pai + 0xE].copy_from_slice(&2_u16.to_le_bytes());
    data[pai + 0xE..pai + 0x10].copy_from_slice(&0_u16.to_le_bytes());
    word(&mut data, pai + 0x14, 8);
    word(&mut data, pai + 0x18, 9);
    let animation = data.as_bclan().unwrap().animation().unwrap().unwrap();
    for i in 0..2 {
        assert_eq!(
            animation.texture(i).err(),
            Some(Error::Invalid("name has no end"))
        );
    }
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
    let mut data = b"CLAN\xFF\xFE\x14\0\0\0\x02\x02".to_vec();
    let size = 0x14 + count * 4 + text.len() as u32;
    for word in [
        0x14 + size,
        1,
        u32::from_le_bytes(*b"pai1"),
        size,
        0,
        count,
        0,
    ] {
        data.extend(word.to_le_bytes());
    }
    for _ in 0..count {
        data.extend((count * 4).to_le_bytes());
    }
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
    let list = view.as_bclan().unwrap().animation().unwrap().unwrap();
    source.read.set(0);
    for i in 0..COUNT as usize {
        assert_eq!(
            list.texture(i).unwrap_err(),
            Error::Unsupported("text is too long")
        );
    }
    // The limit, and a little for the offsets of each.
    assert!(source.read.get() <= u64::from(COUNT) * (0x1000 + 64));
    // One byte less than the limit is a name.
    let data = long_names(1, 4095);
    let view = &data[..];
    let list = view.as_bclan().unwrap().animation().unwrap().unwrap();
    let i = 0;
    assert_eq!(list.texture(i).unwrap().len(), 4095);
}
