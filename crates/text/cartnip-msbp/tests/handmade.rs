//! Files made by hand, for what the fixtures cannot hold: shared items, limits and bad numbers.

mod common;

use cartnip_core::{Confidence, Error, Format, Probe};
use cartnip_msbp::{Kind, Msbp, MsbpExt};
use common::{file, half, offsets16, offsets32, word};

fn probe(data: &[u8]) -> Confidence {
    <Msbp<&[u8]> as Probe<&[u8]>>::probe(&data)
}

#[test]
fn the_magic_and_the_header_are_checked() {
    let good = file(false, 0, 3, &[]);
    assert!(good.as_slice().as_msbp().is_ok());
    assert_eq!(probe(&good), Confidence::Certain);
    // The magic of MSBT is another file.
    let mut other = good.clone();
    other[..8].copy_from_slice(b"MsgStdBn");
    assert!(matches!(
        other.as_slice().as_msbp(),
        Err(Error::BadMagic { .. })
    ));
    assert_eq!(probe(&other), Confidence::No);
    for (at, value) in [(8, 0u8), (0xC, 3), (0xD, 2), (0xD, 5)] {
        let mut bad = good.clone();
        bad[at] = value;
        assert!(matches!(bad.as_slice().as_msbp(), Err(Error::Invalid(_))));
        // The magic is there, and something else disagrees.
        assert_eq!(probe(&bad), Confidence::Likely, "{at} {value}");
    }
    // A size below the header, and one above the file.
    for size in [0x1F, 0x21] {
        let mut bad = good.clone();
        bad[0x12..0x16].copy_from_slice(&word(false, size));
        assert!(Msbp::parse(bad.as_slice()).is_err());
    }
    assert!(Msbp::parse(&good[..0x1F]).is_err());
}

#[test]
fn tags_can_share_what_they_point_at() {
    // Two groups with the same tag, which has the same parameter twice, which is an enum of two values that
    // are the same string.
    for big in [false, true] {
        let strings = b"ab\0cd\0".to_vec();
        let tgl2 = {
            let mut body = offsets16(big, &[12, 12], &strings);
            body.truncate(12 + 3);
            body
        };
        // One parameter: type 9, padding, two values (strings 0 and 1), the name "p".
        let mut param = vec![9, 0];
        param.extend(half(big, 2));
        param.extend(half(big, 0));
        param.extend(half(big, 1));
        param.extend(b"p\0\0\0");
        let tgp2 = offsets16(big, &[8], &param);
        // One tag with the parameter twice, named "t".
        let mut tag = half(big, 2).to_vec();
        tag.extend(half(big, 0));
        tag.extend(half(big, 0));
        tag.extend(b"t\0\0\0");
        let tag2 = offsets16(big, &[8], &tag);
        // Two groups (version 4), each with the tag.
        let mut group = half(big, 7).to_vec();
        group.extend(half(big, 1));
        group.extend(half(big, 0));
        group.extend(b"g\0");
        let tgg2 = offsets16(big, &[12, 12], &group);
        let data = file(
            big,
            0,
            4,
            &[
                (b"TGG2", tgg2),
                (b"TAG2", tag2),
                (b"TGP2", tgp2),
                (b"TGL2", tgl2),
            ],
        );
        let file = data.as_slice().as_msbp().unwrap();
        let groups = file.tag_groups().unwrap().unwrap();
        assert_eq!(groups.len(), 2);
        for i in 0..2 {
            let group = groups.get(i).unwrap();
            assert_eq!((group.id, group.name), (7, &b"g"[..]));
            assert_eq!(group.tags.get(0).unwrap(), 0);
            let tag = file.tags().unwrap().unwrap().get(0).unwrap();
            assert_eq!(tag.name, b"t");
            assert_eq!(tag.parameters.len(), 2);
            let p = file.parameters().unwrap().unwrap().get(0).unwrap();
            assert_eq!((p.kind, p.name), (Kind::Enum, &b"p"[..]));
            let strings = file.tag_strings().unwrap().unwrap();
            assert_eq!(
                strings.get(usize::from(p.values.get(0).unwrap())).unwrap(),
                b"ab"
            );
            assert_eq!(
                strings.get(usize::from(p.values.get(1).unwrap())).unwrap(),
                b"ab"
            );
        }
    }
}

#[test]
fn strings_have_a_limit_and_an_end() {
    for (units, ok) in [(1023, true), (1024, true), (1025, false), (5000, false)] {
        let mut text = vec![b'x'; units];
        text.push(0);
        let data = file(false, 0, 3, &[(b"CTI1", offsets32(false, &[8], &text))]);
        let files = data
            .as_slice()
            .as_msbp()
            .unwrap()
            .source_files()
            .unwrap()
            .unwrap();
        match files.get(0) {
            Ok(name) => assert!(ok && name.len() == units, "{units}"),
            Err(Error::Unsupported(_)) => assert!(!ok, "{units}"),
            Err(e) => panic!("{units}: {e}"),
        }
    }
    // No zero before the end of the section.
    let data = file(false, 0, 3, &[(b"CTI1", offsets32(false, &[8], b"abc"))]);
    let files = data
        .as_slice()
        .as_msbp()
        .unwrap()
        .source_files()
        .unwrap()
        .unwrap();
    assert!(matches!(files.get(0), Err(Error::Invalid(_))));
    // An offset past the end of the section.
    for at in [12, 13, 100, u32::MAX] {
        let data = file(false, 0, 3, &[(b"CTI1", offsets32(false, &[at], b"abc\0"))]);
        let files = data
            .as_slice()
            .as_msbp()
            .unwrap()
            .source_files()
            .unwrap()
            .unwrap();
        assert!(files.get(0).is_err(), "{at}");
    }
    // UTF-16 ends at a zero unit, not at a zero byte: "a\u{100}" has a zero byte inside.
    let text = [0x61, 0x00, 0x00, 0x01, 0x00, 0x00];
    let data = file(true, 1, 3, &[(b"CTI1", offsets32(true, &[8], &text))]);
    let files = data
        .as_slice()
        .as_msbp()
        .unwrap()
        .source_files()
        .unwrap()
        .unwrap();
    assert_eq!(files.get(0).unwrap(), &text[..4]);
    // UTF-32 needs four zero bytes.
    let text = [b'a', 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0];
    let data = file(false, 2, 3, &[(b"CTI1", offsets32(false, &[8], &text))]);
    let files = data
        .as_slice()
        .as_msbp()
        .unwrap()
        .source_files()
        .unwrap()
        .unwrap();
    assert_eq!(files.get(0).unwrap(), &text[..8]);
}

#[test]
fn counts_that_do_not_fit_are_refused() {
    for big in [false, true] {
        for (kind, count) in [
            (b"CLR1", word(big, u32::MAX)),
            (b"ATI2", word(big, 0x2000_0000)),
            (b"SYL3", word(big, 0x1000_0000)),
            (b"CTI1", word(big, 0x4000_0000)),
            (b"FNT1", word(big, 0x100)),
        ] {
            let data = file(big, 0, 3, &[(kind, count.to_vec())]);
            let file = data.as_slice().as_msbp().unwrap();
            let failed = match kind {
                b"CLR1" => file.colors().is_err(),
                b"ATI2" => file.attributes().is_err(),
                b"SYL3" => file.styles().is_err(),
                b"CTI1" => file.source_files().is_err(),
                _ => file.fonts().map(|_| ()).is_err(),
            };
            assert!(failed, "{kind:?}");
        }
        for (kind, count) in [
            (b"TGG2", half(big, u16::MAX)),
            (b"TAG2", half(big, u16::MAX)),
            (b"TGP2", half(big, u16::MAX)),
            (b"TGL2", half(big, u16::MAX)),
        ] {
            let mut body = count.to_vec();
            body.extend([0, 0]);
            let data = file(big, 0, 4, &[(kind, body)]);
            let file = data.as_slice().as_msbp().unwrap();
            let failed = match kind {
                b"TGG2" => file.tag_groups().is_err(),
                b"TAG2" => file.tags().is_err(),
                b"TGP2" => file.parameters().is_err(),
                _ => file.tag_strings().is_err(),
            };
            assert!(failed, "{kind:?}");
        }
    }
}

#[test]
fn types_and_styles() {
    for big in [false, true] {
        let mut ati2 = word(big, 3).to_vec();
        for (kind, index, offset) in [(0u8, 0u16, 0u32), (9, 0, 4), (10, 0, 8)] {
            ati2.extend([kind, 0]);
            ati2.extend(half(big, index));
            ati2.extend(word(big, offset));
        }
        let mut syl3 = word(big, 2).to_vec();
        for n in [1, 2, u32::MAX, 5, 3, 4, 7, u32::MAX] {
            syl3.extend(word(big, n));
        }
        let data = file(big, 0, 3, &[(b"ATI2", ati2), (b"SYL3", syl3)]);
        let file = data.as_slice().as_msbp().unwrap();
        let attributes = file.attributes().unwrap().unwrap();
        assert_eq!(attributes.get(0).unwrap().kind, Kind::Integer(0));
        assert_eq!(attributes.get(1).unwrap().kind, Kind::Enum);
        // 10 is a type that only PylibMS has, for a boolean, and that a file does not use.
        assert!(matches!(attributes.get(2), Err(Error::Invalid(_))));
        // No ALI2 section: the enum is nowhere.
        assert!(file.attribute_enum(0).is_err());
        let styles = file.styles().unwrap().unwrap();
        let s = styles.get(0).unwrap();
        assert_eq!((s.region_width, s.line_number), (1, 2));
        assert_eq!((s.font_index, s.color_index), (None, Some(5)));
        let s = styles.get(1).unwrap();
        assert_eq!((s.font_index, s.color_index), (Some(7), None));
    }
    for code in 0..=5 {
        assert_eq!(Kind::Integer(code).code(), code);
    }
    // The typed view follows PylibMS; Jungle's numbering disagrees on every number and is kept apart.
    use cartnip_msbp::IntType::{self, I16, I32, I8, U16, U32, U8};
    let pylib = [U8, U16, U32, I8, I16, I32];
    let jungle = [I8, U8, I16, U16, I32, U32];
    for code in 0..=5u8 {
        let i = usize::from(code);
        assert_eq!(Kind::Integer(code).int_type(), Some(pylib[i]));
        assert_eq!(IntType::from_jungle_code(code), Some(jungle[i]));
        assert_ne!(pylib[i], jungle[i]);
        assert_eq!(pylib[i].code(), code);
    }
    assert_eq!(IntType::from_code(6), None);
    assert_eq!(IntType::from_jungle_code(6), None);
    assert_eq!(Kind::Float.int_type(), None);
    assert_eq!(
        pylib.map(|t| (t.bits(), t.is_signed())),
        [
            (8, false),
            (16, false),
            (32, false),
            (8, true),
            (16, true),
            (32, true)
        ]
    );
    assert_eq!(
        [Kind::Float, Kind::Double, Kind::String, Kind::Enum].map(Kind::code),
        [6, 7, 8, 9]
    );
}

#[test]
fn fonts_are_read_in_order_and_stop_at_an_error() {
    let mut body = word(false, 3).to_vec();
    body.extend([2, b'a', b'b', 0, 3, b'c']);
    let data = file(false, 0, 3, &[(b"FNT1", body)]);
    let fonts: Vec<_> = data
        .as_slice()
        .as_msbp()
        .unwrap()
        .fonts()
        .unwrap()
        .unwrap()
        .collect();
    // "ab", "" and then a name of 3 bytes where 1 is left.
    assert_eq!(fonts.len(), 3);
    assert_eq!(fonts[0].as_ref().unwrap(), b"ab");
    assert_eq!(fonts[1].as_ref().unwrap(), b"");
    assert!(fonts[2].is_err());
}

#[test]
fn a_group_in_version_3_has_no_id_and_in_version_4_has() {
    for (version, id) in [(3u8, 0u16), (4, 0x1234)] {
        let mut group = vec![];
        if version == 4 {
            group.extend(half(false, 0x1234));
        }
        group.extend(half(false, 0));
        group.extend(b"x\0\0\0");
        let at = 8;
        let data = file(
            false,
            0,
            version,
            &[(b"TGG2", offsets16(false, &[at], &group))],
        );
        let file = data.as_slice().as_msbp().unwrap();
        let g = file.tag_groups().unwrap().unwrap().get(0).unwrap();
        assert_eq!((g.id, g.name), (id, &b"x"[..]));
    }
}
