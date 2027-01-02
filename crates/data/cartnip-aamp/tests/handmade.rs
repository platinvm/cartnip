//! Files made by hand: what is refused, what is invalid, and the limits. Not tried on real files.

mod common;

use cartnip_aamp::{Aamp, AampExt, Kind, Value};
use cartnip_core::{Confidence, Error, Probe};
use common::{cycle, nested, with_params};

fn probe(data: &[u8]) -> Confidence {
    <Aamp<&[u8]> as Probe<&[u8]>>::probe(&data)
}

#[test]
fn the_made_file_is_read() {
    let data = with_params(
        &[(0, 0, 0), (2, 0, 4), (16, 1, 0), (20, 2, 0)],
        &[
            vec![1, 0, 0, 0, 0xFE, 0xFF, 0xFF, 0xFF],
            vec![0; 16],
            b"text\0".to_vec(),
        ],
    );
    let file = data.as_aamp().unwrap();
    assert_eq!(probe(&data), Confidence::Certain);
    assert_eq!(file.kind().unwrap(), b"xml");
    assert_eq!(file.data_version(), 0);
    let object = file.root().object_at(0).unwrap();
    assert_eq!(object.name(), 0x1234);
    assert!(matches!(
        object.parameter_at(0).unwrap().value().unwrap(),
        Value::Bool(true)
    ));
    assert!(matches!(
        object.parameter_at(1).unwrap().value().unwrap(),
        Value::Int(-2)
    ));
    assert!(matches!(
        object.parameter_at(2).unwrap().value().unwrap(),
        Value::Quat(_)
    ));
    let Value::StringRef(text) = object.parameter_at(3).unwrap().value().unwrap() else {
        panic!("a string");
    };
    assert_eq!(text, b"text");
}

#[test]
fn what_is_refused_and_what_is_invalid() {
    let good = with_params(&[(0, 0, 0)], &[vec![1, 0, 0, 0]]);
    let with = |at: usize, bytes: &[u8]| {
        let mut copy = good.clone();
        copy[at..at + bytes.len()].copy_from_slice(bytes);
        copy
    };
    assert!(good.as_aamp().is_ok());
    assert!(matches!(
        with(0, b"AAMQ").as_aamp(),
        Err(Error::BadMagic { .. })
    ));
    assert!(matches!(
        with(4, &[1, 0, 0, 0]).as_aamp(),
        Err(Error::Unsupported("version"))
    ));
    assert!(matches!(
        with(4, &[3, 0, 0, 0]).as_aamp(),
        Err(Error::Invalid("version"))
    ));
    assert!(matches!(
        with(4, &[0, 0, 0, 0]).as_aamp(),
        Err(Error::Invalid("version"))
    ));
    assert!(matches!(
        with(8, &[2, 0, 0, 0]).as_aamp(),
        Err(Error::Unsupported("big endian"))
    ));
    assert!(matches!(
        with(8, &[1, 0, 0, 0]).as_aamp(),
        Err(Error::Unsupported("encoding"))
    ));
    assert!(matches!(
        with(0x34, &[1, 2, 3, 4]).as_aamp(),
        Err(Error::Invalid("root list"))
    ));
    assert!(matches!(
        with(0x14, &[1, 0x10, 0, 0]).as_aamp(),
        Err(Error::Unsupported(_))
    ));
    assert!(good[..0x30].to_vec().as_aamp().is_err());
    assert_eq!(probe(&good[..0x34]), Confidence::Likely);
    assert_eq!(probe(&with(4, &[9, 0, 0, 0])), Confidence::Likely);
    assert_eq!(probe(b"AAM"), Confidence::No);
    assert_eq!(probe(b""), Confidence::No);
}

#[test]
fn a_parameter_of_an_unknown_kind_is_invalid() {
    let data = with_params(&[(21, 0, 0), (255, 0, 0)], &[vec![0; 4]]);
    let object = data.as_aamp().unwrap().root().object_at(0).unwrap();
    for k in 0..2 {
        let param = object.parameter_at(k).unwrap();
        assert!(matches!(
            param.kind(),
            Err(Error::Invalid("parameter type"))
        ));
        assert!(matches!(
            param.value(),
            Err(Error::Invalid("parameter type"))
        ));
    }
}

#[test]
fn fields_and_buffers_that_do_not_fit_are_errors() {
    // A string of 32 bytes needs them all.
    let data = with_params(&[(7, 0, 0)], &[vec![b'a'; 31]]);
    let mut short = data.clone();
    short.truncate(short.len() - 4);
    let param = short
        .as_aamp()
        .unwrap()
        .root()
        .object_at(0)
        .unwrap()
        .parameter_at(0)
        .unwrap();
    assert!(matches!(param.value(), Err(Error::OutOfBounds { .. })));
    // A buffer that says it has 16 million items in a file of 100 bytes.
    let data = with_params(
        &[(13, 0, 4), (19, 0, 4), (9, 0, 4), (12, 0, 4)],
        &[vec![0xFF; 8]],
    );
    let object = data.as_aamp().unwrap().root().object_at(0).unwrap();
    for k in 0..4 {
        assert!(
            matches!(
                object.parameter_at(k).unwrap().value(),
                Err(Error::OutOfBounds { .. })
            ),
            "{k}"
        );
    }
    assert_eq!(
        object.parameter_at(0).unwrap().kind().unwrap(),
        Kind::BufferInt
    );
}

#[test]
fn strings_without_a_size_end_or_are_refused() {
    for (len, ok) in [(0, true), (4095, true), (4096, false), (9000, false)] {
        let mut blob = vec![b'x'; len];
        blob.push(0);
        let data = with_params(&[(20, 0, 0)], &[blob]);
        let param = data
            .as_aamp()
            .unwrap()
            .root()
            .object_at(0)
            .unwrap()
            .parameter_at(0)
            .unwrap();
        match param.value() {
            Ok(Value::StringRef(s)) => assert!(ok && s.len() == len, "{len}"),
            Err(Error::Unsupported("string is too long")) => assert!(!ok, "{len}"),
            other => panic!("{len}: {other:?}"),
        }
    }
    // No zero before the end of the file.
    let data = with_params(&[(20, 0, 0)], &[b"abc".to_vec()]);
    let mut cut = data.clone();
    cut.truncate(cut.len() - 1);
    let param = cut
        .as_aamp()
        .unwrap()
        .root()
        .object_at(0)
        .unwrap()
        .parameter_at(0)
        .unwrap();
    assert!(matches!(
        param.value(),
        Err(Error::Invalid("string has no end"))
    ));
}

#[test]
fn a_list_that_contains_itself_is_too_deep() {
    let data = cycle();
    let file = data.as_aamp().unwrap();
    let last = file.walk().last().unwrap();
    assert!(
        matches!(last, Err(Error::Invalid("nested too deeply"))),
        "{last:?}"
    );
    // By hand too.
    let mut list = file.root();
    let mut depth = 0;
    loop {
        match list.list_at(0) {
            Ok(inner) => list = inner,
            Err(e) => {
                assert!(matches!(e, Error::Invalid("nested too deeply")));
                break;
            }
        }
        depth += 1;
    }
    assert_eq!(depth, cartnip_aamp::MAX_DEPTH - 1);
}

/// Lists that all lead to the next block twice: 2^40 nodes from about 1000 bytes.
#[test]
fn shared_lists_cannot_blow_up_a_walk() {
    let data = nested(&[2; 40]);
    let file = data.as_aamp().unwrap();
    let (mut seen, mut ended) = (0u64, None);
    for item in file.walk() {
        seen += 1;
        if let Err(e) = item {
            ended = Some(e);
            break;
        }
    }
    assert!(
        matches!(
            ended,
            Some(Error::Invalid("too many nodes for the size of the file"))
        ),
        "{ended:?}"
    );
    assert!(seen <= data.len() as u64 * 16 + 1, "{seen}");
    // A shorter chain is walked completely: 1 + 2 + 4 + 8 lists.
    let data = nested(&[2, 2, 2]);
    assert_eq!(
        data.as_aamp().unwrap().walk().filter(Result::is_ok).count(),
        1 + 2 + 4 + 8
    );
}
