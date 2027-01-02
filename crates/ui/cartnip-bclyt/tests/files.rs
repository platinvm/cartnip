//! The expected lines come from the CLYT reader of EveryFileExplorer, see `tools/make_fixtures.py`.

use cartnip_bclyt::{Bclyt, BclytExt, PaneKind};
use cartnip_core::{Bytes, Error, Result, Source, View};
use std::{cell::Cell, fmt::Write};

const LAYOUT: &[u8] = include_bytes!("../../../../testdata/layout.bclyt");
const MINIMAL: &[u8] = include_bytes!("../../../../testdata/minimal.bclyt");
const FILES: [(&[u8], &str); 2] = [
    (
        LAYOUT,
        include_str!("../../../../testdata/layout.bclyt.efe"),
    ),
    (
        MINIMAL,
        include_str!("../../../../testdata/minimal.bclyt.efe"),
    ),
];

fn ascii(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| if b > 127 { '?' } else { b as char })
        .collect()
}

fn bits(x: f32) -> String {
    format!("{:08x}", x.to_bits())
}

fn floats(x: &[f32]) -> String {
    x.iter().map(|&a| bits(a)).collect::<Vec<_>>().join(" ")
}

fn color(x: [u8; 4]) -> String {
    format!("{:02x}{:02x}{:02x}{:02x}", x[0], x[1], x[2], x[3])
}

fn names(list: &cartnip_bclyt::NameList<&[u8]>) -> Result<String> {
    let mut out = Vec::new();
    for i in 0..list.len() {
        out.push(format!("[{}]", ascii(&list.get(i)?.read_all()?)));
    }
    Ok(out.join(" "))
}

/// The lines of EveryFileExplorer's reader, from this crate's. It does not print the padding and the
/// string offset of texts, which this crate does not give.
fn dump(data: &[u8]) -> Result<String> {
    let file = data.as_bclyt()?;
    let mut o = String::new();
    let header_size = u16::from_le_bytes([data[6], data[7]]);
    let _ = writeln!(
        o,
        "H feff {header_size} {:08x} {} {}",
        file.version()?,
        data.len(),
        file.sections().count()
    );
    let layout = file.layout()?;
    let _ = writeln!(
        o,
        "L {} {} {}",
        layout.origin as u32,
        bits(layout.width),
        bits(layout.height)
    );
    if let Some(list) = file.textures()? {
        let _ = writeln!(o, "T {} {}", list.len(), names(&list)?);
    }
    if let Some(list) = file.fonts()? {
        let _ = writeln!(o, "F {} {}", list.len(), names(&list)?);
    }
    if let Some(materials) = file.materials()? {
        let _ = writeln!(o, "M {}", materials.len());
        for i in 0..materials.len() {
            let m = materials.get(i)?;
            let constants = m.constant_colors()?.map(color).join(" ");
            let _ = write!(
                o,
                "m [{}] {} {constants} {:08x} |",
                ascii(m.name()?.as_bytes()),
                color(m.buffer_color()?),
                m.flags()
            );
            for k in 0..m.texture_map_count() {
                let t = m.texture_map(k)?;
                let _ = write!(
                    o,
                    " {} {}{}{}{}",
                    t.texture,
                    t.wrap_s as u8,
                    t.min_filter as u8,
                    t.wrap_t as u8,
                    t.mag_filter as u8
                );
            }
            o.push_str(" |");
            for k in 0..m.texture_matrix_count() {
                let t = m.texture_matrix(k)?;
                let _ = write!(
                    o,
                    " {} {} {}",
                    floats(&t.translation),
                    bits(t.rotation),
                    floats(&t.scale)
                );
            }
            o.push_str(" |");
            for k in 0..m.tex_coord_gen_count() {
                let g = m.tex_coord_gen(k)?;
                let _ = write!(o, " {} {} {}", g[0], g[1], u16::from_le_bytes([g[2], g[3]]));
            }
            let _ = writeln!(o, " | tev {}", m.tev_stage_count());
        }
    }
    for pane in file.panes() {
        let pane = pane?;
        let kind = match pane.kind() {
            PaneKind::Null => "pan1",
            PaneKind::Picture => "pic1",
            PaneKind::Text => "txt1",
            PaneKind::Bounding => "bnd1",
            PaneKind::Window => "wnd1",
            _ => unreachable!(),
        };
        // The reader takes the name and the 8 bytes after it as one, without the zeros.
        let mut name = pane.name()?.0.to_vec();
        name.extend(pane.user_data()?);
        name.retain(|&b| b != 0);
        let (h, v) = pane.origin()?;
        let _ = write!(
            o,
            "P {} {kind} {} {} {} {} [{}] {} {} {} {}",
            pane.depth(),
            pane.flags()?,
            v as u8 * 3 + h as u8,
            pane.alpha()?,
            pane.extra_flags()?,
            ascii(&name),
            floats(&pane.translation()?),
            floats(&pane.rotation()?),
            floats(&pane.scale()?),
            floats(&pane.size()?)
        );
        if let Some(picture) = pane.picture()? {
            let c = picture.vertex_colors()?;
            let _ = write!(
                o,
                " | {} {} {} {} {} {}",
                color(c[0]),
                color(c[1]),
                color(c[2]),
                color(c[3]),
                picture.material()?,
                picture.tex_coord_count()
            );
            for i in 0..picture.tex_coord_count() {
                let t = picture.tex_coords(i)?;
                let _ = write!(
                    o,
                    " {} {} {} {}",
                    floats(&t[0]),
                    floats(&t[1]),
                    floats(&t[2]),
                    floats(&t[3])
                );
            }
        }
        if let Some(text) = pane.text()? {
            let c = text.colors();
            let bytes = text.text_bytes()?.read_all()?.to_vec();
            let units: Vec<String> = bytes
                .chunks(2)
                .map(|u| format!("{:x}", u16::from_le_bytes([u[0], u[1]])))
                .collect();
            let _ = write!(
                o,
                " | {} {} {} {} {} {} {} {} {} {} {} {} [{}]",
                text.capacity(),
                text.length(),
                text.material(),
                text.font(),
                text.position_type(),
                text.alignment(),
                text.flags(),
                color(c[0]),
                color(c[1]),
                floats(&text.font_size()),
                bits(text.char_space()),
                bits(text.line_space()),
                units.join(",")
            );
        }
        o.push('\n');
    }
    for group in file.groups() {
        let group = group?;
        let panes: Vec<String> = (0..group.pane_count())
            .map(|i| Ok(format!("[{}]", ascii(group.pane_name(i)?.as_bytes()))))
            .collect::<Result<_>>()?;
        let _ = writeln!(
            o,
            "G {} [{}] {} {}",
            group.depth(),
            ascii(group.name()?.as_bytes()),
            group.pane_count(),
            panes.join(" ")
        );
    }
    Ok(o)
}

#[test]
fn everything_matches_the_reader_of_everyfileexplorer() {
    for (data, expected) in FILES {
        assert_eq!(dump(data).unwrap(), expected);
    }
}

#[test]
fn sections_and_names() {
    let file = LAYOUT.as_bclyt().unwrap();
    let kinds: Vec<_> = file.sections().map(|s| ascii(&s.kind)).collect();
    assert_eq!(kinds.len(), 23);
    assert_eq!(&kinds[..4], ["lyt1", "txl1", "fnl1", "mat1"]);
    assert_eq!(file.version().unwrap(), 0x0202_0000);
    let usd = file.sections().find(|s| &s.kind == b"usd1").unwrap();
    assert_eq!(&usd.body.read_all().unwrap()[..], [1, 2, 3, 4, 5, 6, 7, 8]);
    let list = file.textures().unwrap().unwrap();
    assert_eq!(&list.get(2).unwrap().read_all().unwrap()[..], b"ccc.bclim");
    assert_eq!(list.get(3), Err(Error::Invalid("no such name")));
    let minimal = MINIMAL.as_bclyt().unwrap();
    assert!(minimal.textures().unwrap().is_none());
    assert!(minimal.fonts().unwrap().is_none());
    assert!(minimal.materials().unwrap().is_none());
    assert_eq!(minimal.panes().count(), 1);
    let materials = file.materials().unwrap().unwrap();
    assert_eq!(
        materials.get(3).err(),
        Some(Error::Invalid("no such material"))
    );
    let m = materials.get(2).unwrap();
    assert_eq!(m.texture_map(3), Err(Error::Invalid("no such texture map")));
    assert_eq!(
        m.texture_matrix(2),
        Err(Error::Invalid("no such texture matrix"))
    );
    assert_eq!(
        m.tex_coord_gen(2),
        Err(Error::Invalid("no such coordinate generator"))
    );
    let pane = file.panes().nth(1).unwrap().unwrap();
    assert!(pane.text().unwrap().is_none());
    assert!(file
        .panes()
        .next()
        .unwrap()
        .unwrap()
        .picture()
        .unwrap()
        .is_none());
}

/// Every getter, whatever the file says. Errors are fine, panics and endless loops are not.
fn walk(data: &[u8]) {
    let Ok(file) = data.as_bclyt() else { return };
    let _ = file.version();
    let _ = file.layout();
    assert!(file.sections().count() <= data.len() / 8);
    for list in [file.textures(), file.fonts()]
        .into_iter()
        .flatten()
        .flatten()
    {
        for i in 0..list.len().min(64) {
            let _ = list.get(i);
        }
    }
    if let Ok(Some(materials)) = file.materials() {
        for i in 0..materials.len().min(64) {
            let Ok(m) = materials.get(i) else { continue };
            let _ = (m.name(), m.buffer_color(), m.constant_colors());
            for k in 0..4 {
                let _ = (m.texture_map(k), m.texture_matrix(k), m.tex_coord_gen(k));
            }
        }
    }
    for pane in file.panes().take(1000) {
        let Ok(pane) = pane else { break };
        let _ = (
            pane.flags(),
            pane.origin(),
            pane.alpha(),
            pane.name(),
            pane.size(),
        );
        let _ = (
            pane.translation(),
            pane.rotation(),
            pane.scale(),
            pane.user_data(),
        );
        if let Ok(Some(picture)) = pane.picture() {
            for i in 0..picture.tex_coord_count().min(64) {
                let _ = picture.tex_coords(i);
            }
            let _ = (picture.vertex_colors(), picture.material());
        }
        if let Ok(Some(text)) = pane.text() {
            if let Ok(bytes) = text.text_bytes() {
                assert!(bytes.size() <= data.len() as u64);
            }
        }
    }
    for group in file.groups().take(1000) {
        let Ok(group) = group else { break };
        for i in 0..group.pane_count().min(64) {
            let _ = group.pane_name(i);
        }
    }
}

#[test]
fn damaged_and_cut_files_never_panic() {
    for (file, _) in FILES {
        for end in 0..file.len() {
            assert!(file[..end].as_bclyt().is_err(), "cut at {end}");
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
        // The headers of the sections and the fields of the first 0x200 bytes of each section: every
        // word of the small file, and of the big one the words that start a section or follow.
        let words: Vec<usize> = (0..file.len().min(0x180) - 3).step_by(4).collect();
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

/// Where the section of a kind starts, counting the `n`th.
fn section(data: &[u8], kind: &[u8; 4], n: usize) -> usize {
    let mut at = 0x14;
    let mut seen = 0;
    while at < data.len() {
        if &data[at..at + 4] == kind {
            if seen == n {
                return at;
            }
            seen += 1;
        }
        at += u32::from_le_bytes(data[at + 4..at + 8].try_into().unwrap()) as usize;
    }
    panic!("no such section");
}

#[test]
fn what_is_refused_and_what_is_invalid() {
    let mut data = LAYOUT.to_vec();
    data[4..6].copy_from_slice(&[0xFE, 0xFF]);
    assert_eq!(
        data.as_bclyt().err(),
        Some(Error::Unsupported("big-endian"))
    );
    data[4..6].copy_from_slice(&[1, 2]);
    assert_eq!(
        data.as_bclyt().err(),
        Some(Error::Invalid("byte order mark"))
    );
    let mut data = LAYOUT.to_vec();
    data[6] = 0x10;
    assert_eq!(data.as_bclyt().err(), Some(Error::Invalid("header size")));
    // A section too small to have its own header.
    let mut data = LAYOUT.to_vec();
    word(&mut data, 0x18, 4);
    assert_eq!(data.as_bclyt().err(), Some(Error::Invalid("section size")));
    // A screen origin that does not exist.
    let mut data = LAYOUT.to_vec();
    word(&mut data, 0x1C, 2);
    assert_eq!(
        data.as_bclyt().unwrap().layout(),
        Err(Error::Invalid("screen origin"))
    );
    // No lyt1 section at all.
    let mut data = LAYOUT.to_vec();
    data[0x14..0x18].copy_from_slice(b"xxx1");
    assert_eq!(
        data.as_bclyt().unwrap().layout(),
        Err(Error::Invalid("no lyt1 section"))
    );
    // Values of a material that the format does not have.
    let mat = section(LAYOUT, b"mat1", 0);
    let mut data = LAYOUT.to_vec();
    let materials_at =
        u32::from_le_bytes(data[mat + 8 + 4 + 8..mat + 8 + 4 + 12].try_into().unwrap()) as usize;
    let first_map = mat + materials_at + 0x34;
    data[first_map + 2] = 3;
    assert_eq!(
        data.as_bclyt()
            .unwrap()
            .materials()
            .unwrap()
            .unwrap()
            .get(2)
            .unwrap()
            .texture_map(0),
        Err(Error::Invalid("texture wrap"))
    );
    data[first_map + 2] = 8;
    assert_eq!(
        data.as_bclyt()
            .unwrap()
            .materials()
            .unwrap()
            .unwrap()
            .get(2)
            .unwrap()
            .texture_map(0),
        Err(Error::Invalid("texture filter"))
    );
    word(&mut data, mat + 8 + 4, 4);
    assert_eq!(
        data.as_bclyt()
            .unwrap()
            .materials()
            .unwrap()
            .unwrap()
            .get(0)
            .err(),
        Some(Error::Invalid("material offset"))
    );
    // A pane with an origin that does not exist.
    let mut data = LAYOUT.to_vec();
    data[section(LAYOUT, b"pan1", 0) + 8 + 1] = 9;
    assert_eq!(
        data.as_bclyt().unwrap().panes().next().unwrap().err(),
        Some(Error::Invalid("pane origin"))
    );
}

#[test]
fn unbalanced_children_are_errors() {
    // `pas1` before any pane, and one `pae1` too many.
    let mut data = LAYOUT.to_vec();
    let at = section(LAYOUT, b"pan1", 0);
    data[at..at + 4].copy_from_slice(b"pas1");
    let first = data.as_bclyt().unwrap().panes().next().unwrap();
    assert_eq!(
        first.err(),
        Some(Error::Invalid("children of no known pane"))
    );
    let mut data = LAYOUT.to_vec();
    let at = section(LAYOUT, b"pas1", 0);
    data[at..at + 4].copy_from_slice(b"pae1");
    let errors: Vec<_> = data
        .as_bclyt()
        .unwrap()
        .panes()
        .filter_map(|p| p.err())
        .collect();
    assert_eq!(
        errors,
        [Error::Invalid("end of children that did not start")]
    );
    let mut data = LAYOUT.to_vec();
    let at = section(LAYOUT, b"grs1", 0);
    data[at..at + 4].copy_from_slice(b"gre1");
    let errors: Vec<_> = data
        .as_bclyt()
        .unwrap()
        .groups()
        .filter_map(|p| p.err())
        .collect();
    assert_eq!(
        errors,
        [Error::Invalid("end of members that did not start")]
    );
    let mut data = LAYOUT.to_vec();
    let at = section(LAYOUT, b"grp1", 0);
    data[at..at + 4].copy_from_slice(b"grs1");
    let errors: Vec<_> = data
        .as_bclyt()
        .unwrap()
        .groups()
        .filter_map(|p| p.err())
        .collect();
    assert_eq!(errors, [Error::Invalid("members of no group")]);
}

#[test]
fn texts_can_be_empty_and_must_end() {
    let at = section(LAYOUT, b"txt1", 0);
    let size = u32::from_le_bytes(LAYOUT[at + 4..at + 8].try_into().unwrap());
    let offset = at + 8 + 0x44 + 12;
    let text = |data: &[u8]| {
        let file = data.as_bclyt().unwrap();
        let pane = file
            .panes()
            .find(|p| p.as_ref().unwrap().kind() == PaneKind::Text)
            .unwrap()
            .unwrap();
        pane.text().unwrap().unwrap().text_bytes().map(|b| b.size())
    };
    assert_eq!(text(LAYOUT), Ok(10));
    // The string starts at the end of the section: no characters.
    let mut data = LAYOUT.to_vec();
    word(&mut data, offset, size);
    assert_eq!(text(&data), Ok(0));
    // Before the contents, and after the end of the section.
    word(&mut data, offset, 4);
    assert_eq!(text(&data), Err(Error::Invalid("text offset")));
    word(&mut data, offset, size + 4);
    assert!(text(&data).is_err());
    // The zero that ends the text is missing: the last 2 characters of the section are not 0.
    let mut data = LAYOUT.to_vec();
    let end = at + size as usize;
    data[end - 4..end].copy_from_slice(&[b'a', 0, b'b', 0]);
    assert_eq!(text(&data), Err(Error::Invalid("text has no end")));
}

#[test]
fn the_probe_follows_the_rule() {
    use cartnip_core::{Confidence, Probe};
    assert_eq!(Bclyt::probe(&LAYOUT), Confidence::Certain);
    assert_eq!(Bclyt::probe(&&LAYOUT[..100]), Confidence::Likely);
    assert_eq!(Bclyt::probe(&&b"NOPE"[..]), Confidence::No);
}

#[test]
fn the_padding_after_the_texture_coordinate_count_is_not_part_of_it() {
    let at = section(LAYOUT, b"pic1", 0) + 8 + 0x44 + 0x12;
    let count = |data: &[u8]| {
        let file = data.as_bclyt().unwrap();
        let pane = file
            .panes()
            .find(|p| p.as_ref().unwrap().kind() == PaneKind::Picture);
        pane.unwrap()
            .unwrap()
            .picture()
            .map(|p| p.unwrap().tex_coord_count())
    };
    let mut data = LAYOUT.to_vec();
    assert_eq!(count(&data), Ok(2));
    data[at + 1] = 0xFF;
    assert_eq!(count(&data), Ok(2));
    // A count the section is too short for is an error, not a read of the next section.
    data[at] = 0xFF;
    assert!(count(&data).is_err());
}

/// A section of a kind that is not read, between a pane and its children.
#[test]
fn children_after_a_section_that_is_not_read_are_not_the_last_panes() {
    // A `prt1` (an empty one: it is skipped) before the first `pas1`, which follows a pane.
    let mut data = LAYOUT.to_vec();
    let at = section(LAYOUT, b"pas1", 0);
    data.splice(at..at, [b'p', b'r', b't', b'1', 8, 0, 0, 0]);
    let (size, count) = (
        data.len() as u32,
        u16::from_le_bytes([data[0x10], data[0x11]]) + 1,
    );
    word(&mut data, 0xC, size);
    data[0x10..0x12].copy_from_slice(&count.to_le_bytes());
    let errors: Vec<_> = data
        .as_bclyt()
        .unwrap()
        .panes()
        .filter_map(|p| p.err())
        .collect();
    assert_eq!(errors, [Error::Invalid("children of no known pane")]);
}

/// A layout with only a list of textures: offsets, which count from the end of the count, and text.
fn texture_list(offsets: &[u32], text: &[u8]) -> Vec<u8> {
    let mut body = (offsets.len() as u32).to_le_bytes().to_vec();
    body.extend(offsets.iter().flat_map(|offset| offset.to_le_bytes()));
    body.extend(text);
    let mut data = b"CLYT\xFF\xFE\x14\0\0\0\x02\x02".to_vec();
    data.extend((0x14 + 8 + body.len() as u32).to_le_bytes());
    data.extend(1u32.to_le_bytes());
    data.extend(b"txl1");
    data.extend((8 + body.len() as u32).to_le_bytes());
    data.extend(body);
    data
}

/// Counts the bytes that are read.
#[derive(Debug)]
struct Counting {
    data: Vec<u8>,
    read: Cell<u64>,
}

impl Source for Counting {
    fn size(&self) -> u64 {
        self.data.size()
    }
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        self.read.set(self.read.get() + buf.len() as u64);
        self.data.read_at(offset, buf)
    }
}

#[test]
fn names_are_read_without_the_rest_of_the_section() {
    const COUNT: u32 = 2000;
    // Every name is the same text, which ends far away.
    let mut text = vec![b'a'; 1 << 20];
    text.push(0);
    let source = Counting {
        data: texture_list(&[COUNT * 4; COUNT as usize], &text),
        read: Cell::new(0),
    };
    let list = View::new(&source).as_bclyt().unwrap().textures().unwrap();
    let list = list.unwrap();
    source.read.set(0);
    for index in 0..list.len() {
        assert_eq!(
            list.get(index).unwrap_err(),
            Error::Unsupported("name is too long")
        );
    }
    // The offset and at most 4096 bytes for each name.
    assert!(source.read.get() <= u64::from(COUNT) * (4 + 0x1000));
}

#[test]
fn the_longest_name_has_4095_bytes() {
    let get = |text: &[u8]| {
        let data = texture_list(&[4], text);
        let list = data.as_bclyt().unwrap().textures().unwrap().unwrap();
        list.get(0).map(|name| name.size())
    };
    let name = |len: usize, after: &[u8]| [&vec![b'a'; len][..], after].concat();
    assert_eq!(get(&name(4095, b"\0")), Ok(4095));
    assert_eq!(get(&name(4095, b"\0rest")), Ok(4095));
    assert_eq!(
        get(&name(4096, b"\0")),
        Err(Error::Unsupported("name is too long"))
    );
    // The section ends before the name does.
    for len in [0, 1, 4096] {
        assert_eq!(get(&name(len, b"")), Err(Error::Invalid("name has no end")));
    }
}
