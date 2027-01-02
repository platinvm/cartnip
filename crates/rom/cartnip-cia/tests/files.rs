//! `test.cia` and `meta.cia` are synthetic. pyctr 0.7.6 read them back in `tools/make_fixtures.py` and
//! wrote what it found to `*.fields`: the offset and size of the certificates, ticket, title
//! metadata and meta section, and each content's id, index, encryption flag, offset and size. The
//! metadata of `test.cia` lists a third content that the file leaves out, and `meta.cia` uses the
//! other signature type, has a meta section and one encrypted content. Not tried on real files.

use cartnip_cia::{Cia, CiaExt};
use cartnip_core::{Confidence, Probe};

const FILES: [(&[u8], &str); 2] = [
    (
        include_bytes!("../../../../testdata/test.cia"),
        include_str!("../../../../testdata/test.cia.fields"),
    ),
    (
        include_bytes!("../../../../testdata/meta.cia"),
        include_str!("../../../../testdata/meta.cia.fields"),
    ),
];

/// The numbers after `name` on each line that starts with it.
fn lines(fields: &str, name: &str) -> Vec<Vec<u64>> {
    fields
        .lines()
        .filter(|line| line.split(' ').next() == Some(name))
        .map(|line| {
            line.split(' ')
                .skip(1)
                .map(|v| v.parse().unwrap())
                .collect()
        })
        .collect()
}

fn place(whole: &[u8], part: &[u8]) -> Vec<u64> {
    vec![
        (part.as_ptr() as usize - whole.as_ptr() as usize) as u64,
        part.len() as u64,
    ]
}

#[test]
fn sections_and_contents_like_pyctr() {
    for (file, fields) in FILES {
        let cia = file.as_cia().unwrap();
        assert_eq!(
            place(file, cia.certificates().unwrap()),
            lines(fields, "certificates")[0]
        );
        assert_eq!(
            place(file, cia.ticket().unwrap()),
            lines(fields, "ticket")[0]
        );
        assert_eq!(place(file, cia.tmd().unwrap()), lines(fields, "tmd")[0]);
        match (cia.meta().unwrap(), lines(fields, "meta").first()) {
            (Some(meta), Some(want)) => assert_eq!(&place(file, meta), want),
            (None, None) => {}
            (ours, theirs) => panic!("{:?} against {theirs:?}", ours.map(<[u8]>::len)),
        }
        let want = lines(fields, "content");
        assert_eq!(want.len() as u64, lines(fields, "contents")[0][0]);
        let found: Vec<_> = cia.contents().unwrap().map(Result::unwrap).collect();
        assert_eq!(found.len(), want.len());
        for (content, want) in found.iter().zip(&want) {
            let theirs = (u64::from(content.id), u64::from(content.index));
            assert_eq!(theirs, (want[0], want[1]));
            assert_eq!(u64::from(content.encrypted), want[2]);
            assert_eq!(place(file, content.data), want[3..]);
            // Every content is a program or data archive, except the last one in `meta.cia`.
            if content.data.len() > 0x40 {
                assert_eq!(&content.data[0x100..0x104], b"NCCH");
            }
        }
    }
}

#[test]
fn the_file_can_leave_contents_out() {
    let cia = FILES[0].0.as_cia().unwrap();
    assert!(cia.certificates().unwrap().iter().all(|&b| b == b'C'));
    assert!(cia.ticket().unwrap().iter().all(|&b| b == b'T'));
    assert!(cia.meta().unwrap().is_none());
    // The metadata lists three contents, but the file includes only two.
    let ids: Vec<_> = cia.contents().unwrap().map(|c| c.unwrap().id).collect();
    assert_eq!(ids, [7, 9]);
    let cia = FILES[1].0.as_cia().unwrap();
    assert_eq!(cia.meta().unwrap().unwrap()[..4], [0, 1, 2, 3]);
    let found: Vec<_> = cia.contents().unwrap().map(|c| c.unwrap()).collect();
    assert_eq!(
        found.iter().map(|c| c.encrypted).collect::<Vec<_>>(),
        [true, false, false]
    );
}

#[test]
fn cut_files_are_rejected() {
    let file = FILES[0].0;
    assert!((&file[..file.len() - 1]).as_cia().is_err());
    assert!((&file[..0x10]).as_cia().is_err());
    assert!(b"".as_cia().is_err());
    // Without the contents that follow the metadata, the contents cannot be found.
    let meta = FILES[1].0;
    assert!((&meta[..meta.len() - 1]).as_cia().is_err());
}

#[test]
fn mostly_zeros_are_not_a_cia() {
    let mut file = vec![0; 0x2040];
    file[..2].copy_from_slice(&[0x20, 0x20]);
    assert_eq!(Cia::probe(&&file[..]), Confidence::No);
    for (file, _) in FILES {
        assert_eq!(Cia::probe(&file), Confidence::Likely); // there is no magic number
    }
    assert_eq!(
        Cia::probe(&&include_bytes!("../../../../testdata/test.cxi")[..]),
        Confidence::No
    );
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    let _ = Cia::probe(&data);
    let Ok(cia) = data.as_cia() else { return };
    for part in [cia.certificates(), cia.ticket(), cia.tmd()]
        .into_iter()
        .flatten()
    {
        assert!(part.len() <= data.len());
    }
    if let Ok(Some(meta)) = cia.meta() {
        assert!(meta.len() <= data.len());
    }
    let contents = cia.contents();
    if let Ok(contents) = contents {
        for content in contents {
            match content {
                Ok(content) => assert!(content.data.len() <= data.len()),
                Err(_) => break,
            }
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for (file, _) in FILES {
        // The certificates and contents are never read: damage the headers and sample the rest.
        let head = 0x2040 + 0xA00 + 0x350 + 0xC00;
        for i in (0..file.len()).filter(|&i| i < head + 0x100 || i % 211 == 0) {
            for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, file[i] ^ 0x55] {
                let mut damaged = file.to_vec();
                damaged[i] = value;
                use_it(&damaged);
            }
        }
        for len in (0..=file.len()).filter(|&len| len < head + 0x100 || len % 53 == 0) {
            use_it(&file[..len]);
        }
    }
}
