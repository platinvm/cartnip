//! Files made by hand: what is refused, what is invalid, tags and text. Not tried on real files.

mod common;

use cartnip_core::{Confidence, Error, Probe};
use cartnip_msbt::{Msbt, MsbtExt, Part};
use common::{file, lbl1, txt2, txt2_raw, utf16};

fn probe(data: &[u8]) -> Confidence {
    <Msbt<&[u8]> as Probe<&[u8]>>::probe(&data)
}

/// A tag as a tuple: whether it closes, its group and index, and its parameters.
fn tag(part: &Result<Part<'_>, Error>) -> Option<(bool, u16, u16, Vec<u8>)> {
    match part {
        Ok(Part::Tag(t)) => Some((t.closing, t.group, t.index, t.params.to_vec())),
        _ => None,
    }
}

fn parts(data: &[u8], index: usize) -> Vec<Result<Part<'_>, Error>> {
    let file = data.as_msbt().unwrap();
    let raw = file.messages().unwrap().unwrap().get(index).unwrap();
    // `raw` borrows from `data`, so the parts can outlive it.
    let raw: &[u8] = &data[raw.as_ptr() as usize - data.as_ptr() as usize..][..raw.len()];
    file.parts(raw).collect()
}

#[test]
fn what_is_refused_and_what_is_invalid() {
    let good = file(
        false,
        1,
        3,
        &[(b"TXT2", txt2(false, &[utf16(false, &[0x41, 0])]))],
    );
    assert!(good.as_msbt().is_ok());
    assert_eq!(probe(&good), Confidence::Certain);
    let with = |at: usize, bytes: &[u8]| {
        let mut copy = good.clone();
        copy[at..at + bytes.len()].copy_from_slice(bytes);
        copy
    };
    assert!(matches!(
        with(0, b"MsgStdBm").as_msbt(),
        Err(Error::BadMagic { .. })
    ));
    assert!(matches!(
        with(8, &[1, 1]).as_msbt(),
        Err(Error::Invalid("byte order"))
    ));
    assert!(matches!(
        with(0xC, &[3]).as_msbt(),
        Err(Error::Invalid("encoding"))
    ));
    for version in [0, 1, 2, 5, 255] {
        assert!(
            matches!(
                with(0xD, &[version]).as_msbt(),
                Err(Error::Invalid("version"))
            ),
            "{version}"
        );
    }
    for version in [3, 4] {
        assert!(with(0xD, &[version]).as_msbt().is_ok());
    }
    assert!(matches!(
        with(0x12, &[0x1F, 0, 0, 0]).as_msbt(),
        Err(Error::Invalid("file size"))
    ));
    assert!(matches!(
        with(0x12, &[0xFF; 4]).as_msbt(),
        Err(Error::OutOfBounds { .. })
    ));
    // More sections than there are.
    assert!(matches!(
        with(0xE, &[2, 0]).as_msbt(),
        Err(Error::OutOfBounds { .. })
    ));
    // A section that is longer than the file.
    assert!(matches!(
        with(0x24, &[0xFF; 4]).as_msbt(),
        Err(Error::OutOfBounds { .. })
    ));
    // The file size field cuts the file: what follows is not read.
    let mut long = good.clone();
    long.extend([1, 2, 3]);
    assert!(long.as_msbt().is_ok());
    assert_eq!(probe(&good[..0x22]), Confidence::Likely);
    assert_eq!(probe(b"MsgS"), Confidence::Likely);
    assert_eq!(probe(b"Msg"), Confidence::No);
}

#[test]
fn counts_that_do_not_fit_are_errors() {
    let big_count = [0xFF; 4];
    for (kind, body) in [
        (b"TXT2", big_count.to_vec()),
        (b"LBL1", big_count.to_vec()),
        (b"NLI1", big_count.to_vec()),
    ] {
        let data = file(false, 1, 3, &[(kind, body)]);
        let file = data.as_msbt().unwrap();
        let results = [
            file.messages().err(),
            file.labels().err(),
            file.number_labels().err(),
        ];
        assert_eq!(
            results
                .iter()
                .filter(|r| matches!(r, Some(Error::OutOfBounds { .. })))
                .count(),
            1,
            "{kind:?}"
        );
    }
    // A count and a size whose product does not fit in 32 bits.
    let mut body = [0xFF; 4].to_vec();
    body.extend([0xFF; 4]);
    let data = file(true, 1, 3, &[(b"ATR1", body)]);
    assert!(matches!(
        data.as_msbt().unwrap().attributes(),
        Err(Error::OutOfBounds { .. })
    ));
}

#[test]
fn messages_must_be_in_order() {
    let text = utf16(false, &[0x41, 0x42, 0]);
    // The second starts before the first.
    let data = file(false, 1, 3, &[(b"TXT2", txt2_raw(false, &[16, 12], &text))]);
    assert!(matches!(
        data.as_msbt().unwrap().messages(),
        Err(Error::Invalid("message offsets"))
    ));
    // The last starts after the end of the section.
    let data = file(
        false,
        1,
        3,
        &[(b"TXT2", txt2_raw(false, &[12, 0x1000], &text))],
    );
    let messages = data.as_msbt().unwrap().messages().unwrap().unwrap();
    assert!(messages.get(1).is_err());
    // The first ends where the next starts, with no zero between: that is the end.
    let data = file(
        false,
        1,
        3,
        &[(
            b"TXT2",
            txt2_raw(
                false,
                &[12, 16],
                &utf16(false, &[0x41, 0x42, 0x43, 0x44, 0]),
            ),
        )],
    );
    let messages = data.as_msbt().unwrap().messages().unwrap().unwrap();
    assert_eq!(messages.get(0).unwrap(), &utf16(false, &[0x41, 0x42])[..]);
    assert_eq!(messages.get(1).unwrap(), &utf16(false, &[0x43, 0x44])[..]);
}

#[test]
fn groups_of_labels_must_be_in_order_and_apart() {
    let one = [b"\x01a".to_vec(), 7u32.to_le_bytes().to_vec()].concat();
    // Two slots that both point at the same label.
    let data = file(
        false,
        1,
        3,
        &[(b"LBL1", lbl1(false, &[(1, 20), (1, 20)], &one))],
    );
    let labels = data.as_msbt().unwrap().labels().unwrap().unwrap();
    let all: Vec<_> = labels.iter().collect();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].as_ref().unwrap().index, 7);
    assert!(matches!(all[1], Err(Error::Invalid("label offsets"))));
    // A group inside the table of slots.
    let data = file(false, 1, 3, &[(b"LBL1", lbl1(false, &[(1, 0)], &one))]);
    let labels = data.as_msbt().unwrap().labels().unwrap().unwrap();
    assert!(matches!(
        labels.iter().next(),
        Some(Err(Error::Invalid("label offsets")))
    ));
    // A group that claims 4 billion labels ends at the end of the section.
    let data = file(
        false,
        1,
        3,
        &[(b"LBL1", lbl1(false, &[(u32::MAX, 12)], &one))],
    );
    let labels = data.as_msbt().unwrap().labels().unwrap().unwrap();
    let all: Vec<_> = labels.iter().collect();
    assert!(all.len() < 10 && all.last().unwrap().is_err());
    assert_eq!(labels.find(b"a").unwrap(), Some(7));
    // No slots: nothing can be found, and nothing divides by zero.
    let data = file(false, 1, 3, &[(b"LBL1", lbl1(false, &[], b""))]);
    let labels = data.as_msbt().unwrap().labels().unwrap().unwrap();
    assert_eq!(labels.find(b"a").unwrap(), None);
    assert_eq!(labels.slot_of(b"a"), None);
    assert_eq!(labels.iter().count(), 0);
}

#[test]
fn tags_and_text_in_utf16() {
    for big in [false, true] {
        let u = |units: &[u16]| utf16(big, units);
        let texts = [
            // A, an opening tag of group 0 index 0 with four bytes of parameters, a closing tag, B.
            u(&[0x41, 0xE, 0, 0, 4, 0xA1A2, 0xA3A4, 0xF, 0, 0, 0x42, 0]),
            // A tag cut off.
            u(&[0x41, 0xE, 1, 2]),
            // A cut parameter list.
            u(&[0x41, 0xE, 1, 2, 9, 0x4242, 0]),
            // A lone surrogate, and a surrogate pair.
            u(&[0xD800, 0x41, 0]),
            u(&[0xD83D, 0xDE00, 0xDC00, 0]),
            u(&[0x41, 0xDC00, 0]),
        ];
        let data = file(big, 1, 3, &[(b"TXT2", txt2(big, &texts))]);
        let first = parts(&data, 0);
        assert_eq!(first.len(), 4);
        assert_eq!(first[0], Ok(Part::Char('A')));
        // The group and the index are zero, and the text goes on after them.
        assert_eq!(
            tag(&first[1]),
            Some((
                false,
                0,
                0,
                if big {
                    vec![0xA1, 0xA2, 0xA3, 0xA4]
                } else {
                    vec![0xA2, 0xA1, 0xA4, 0xA3]
                }
            ))
        );
        assert_eq!(tag(&first[2]), Some((true, 0, 0, vec![])));
        assert_eq!(first[3], Ok(Part::Char('B')));
        for (index, len) in [(1, 2), (2, 2), (3, 1), (5, 2)] {
            let result = parts(&data, index);
            assert_eq!(result.len(), len, "{index}");
            assert!(result.last().unwrap().is_err(), "{index}");
        }
        // After the error, nothing more.
        assert_eq!(
            parts(&data, 4),
            vec![Ok(Part::Char('\u{1F600}')), Err(Error::Invalid("text"))]
        );
    }
}

#[test]
fn text_in_utf8_and_utf32() {
    let texts = [
        b"a\xC3\xA9\xE6\x97\xA5\xF0\x9F\x98\x80\0".to_vec(),
        b"\xC3\0".to_vec(),
        b"\xC0\x80\0".to_vec(),
        b"\xF5\x80\x80\x80\0".to_vec(),
        b"x\x00\x02\x00\x01\x00\x5Aend\0".to_vec(),
    ];
    let data = file(false, 0, 4, &[(b"TXT2", txt2(false, &texts))]);
    let first: Vec<_> = parts(&data, 0).into_iter().map(Result::unwrap).collect();
    assert_eq!(
        first,
        ["a", "\u{e9}", "\u{65e5}", "\u{1F600}"]
            .iter()
            .flat_map(|s| s.chars().map(Part::Char))
            .collect::<Vec<_>>()
    );
    for index in 1..4 {
        assert!(parts(&data, index).last().unwrap().is_err(), "{index}");
    }
    let tagged = parts(&data, 4);
    assert_eq!(tagged.len(), 5);
    assert_eq!(tag(&tagged[1]), Some((false, 1, 2, vec![0x5A])));
    // UTF-32: a character that does not exist.
    let w = |units: &[u32]| {
        units
            .iter()
            .flat_map(|u| u.to_be_bytes())
            .collect::<Vec<u8>>()
    };
    let texts = [w(&[0x41, 0x1F600, 0]), w(&[0x110000, 0]), w(&[0xD800, 0])];
    let data = file(true, 2, 4, &[(b"TXT2", txt2(true, &texts))]);
    assert_eq!(
        parts(&data, 0),
        vec![Ok(Part::Char('A')), Ok(Part::Char('\u{1F600}'))]
    );
    assert_eq!(parts(&data, 1), vec![Err(Error::Invalid("text"))]);
    assert_eq!(parts(&data, 2), vec![Err(Error::Invalid("text"))]);
}

/// Offsets that alternate between two places would make every other message a scan of the whole text:
/// the table is refused as a whole, before any message is read.
#[test]
fn alternating_offsets_are_refused_at_once() {
    for big in [false, true] {
        let n = 20_000u32;
        let start = 4 + n * 4;
        let offsets: Vec<u32> = (0..n)
            .map(|i| if i % 2 == 0 { start } else { start + 500_000 })
            .collect();
        let text = vec![b'a'; 1_000_000];
        let data = file(big, 0, 3, &[(b"TXT2", txt2_raw(big, &offsets, &text))]);
        let msbt = data.as_slice().as_msbt().unwrap();
        assert!(matches!(msbt.messages(), Err(Error::Invalid(_))));
    }
}
