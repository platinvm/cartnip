//! `test.cci` is synthetic: a program in partition 0 and data archives in 1 and 7. pyctr 0.7.6 read it
//! back in `tools/make_fixtures.py` and wrote the media id and the offset and size of each partition
//! to `test.cci.fields`. pyctr ignores the media unit size in the flags, so that is checked against
//! the fixture script only. Not tried on real files.

use cartnip_core::{Confidence, Probe};
use cartnip_ncsd::{Ncsd, NcsdExt};

const FILE: &[u8] = include_bytes!("../../../../testdata/test.cci");
const FIELDS: &str = include_str!("../../../../testdata/test.cci.fields");

/// The numbers after `name` on each line that starts with it.
fn lines(name: &str) -> Vec<Vec<u64>> {
    FIELDS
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

#[test]
fn partitions_like_pyctr() {
    let ncsd = FILE.as_ncsd().unwrap();
    assert_eq!(ncsd.media_id(), lines("media_id")[0][0]);
    let found = lines("partition");
    assert_eq!(found.len(), 3);
    for index in 0..8 {
        let part = ncsd.partition(index).unwrap();
        match found.iter().find(|p| p[0] == index as u64) {
            Some(want) => {
                let part = part.unwrap();
                let at = part.as_ptr() as usize - FILE.as_ptr() as usize;
                assert_eq!((at as u64, part.len() as u64), (want[1], want[2]));
                assert_eq!(&part[0x100..0x104], b"NCCH");
            }
            None => assert!(part.is_none(), "{index}"),
        }
    }
    assert!(ncsd.partition(8).unwrap().is_none());
    assert!(ncsd.partition(usize::MAX).unwrap().is_none());
}

#[test]
fn cut_partition_is_an_error() {
    let cut = &FILE[..FILE.len() - 1];
    let ncsd = cut.as_ncsd().unwrap();
    assert!(ncsd.partition(0).is_ok());
    assert!(ncsd.partition(7).is_err());
    assert!((&FILE[..0x1FF]).as_ncsd().is_err());
    assert!(b"".as_ncsd().is_err());
    assert!(include_bytes!("../../../../testdata/test.cxi")
        .as_ncsd()
        .is_err());
}

#[test]
fn the_media_unit_size_scales_partitions() {
    // The unit doubles, so partition 1, which starts at unit 0xCC, moves to 0x33 * 0x400.
    let mut file = FILE.to_vec();
    file.resize(0x20000, 0);
    file[0x18E] = 1;
    let part = file.as_ncsd().unwrap().partition(1).unwrap().unwrap();
    assert_eq!(
        part.as_ptr() as usize - file.as_ptr() as usize,
        0x33 * 0x400
    );
    file[0x18E] = 0xFF; // capped, so a huge shift cannot overflow
    assert!(file.as_ncsd().unwrap().partition(1).is_err());
}

#[test]
fn a_signature_alone_is_not_certain() {
    let mut file = vec![0; 0x200];
    file[0x100..0x104].copy_from_slice(b"NCSD");
    assert_eq!(Ncsd::probe(&&file[..]), Confidence::Likely);
    assert_eq!(Ncsd::probe(&FILE), Confidence::Certain);
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    let _ = Ncsd::probe(&data);
    let Ok(ncsd) = data.as_ncsd() else { return };
    let _ = ncsd.media_id();
    for index in 0..9 {
        if let Ok(Some(part)) = ncsd.partition(index) {
            assert!(part.len() <= data.len());
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    // The partitions hold data the crate never reads: damage the header and sample the rest.
    for i in (0..FILE.len()).filter(|&i| i < 0x4200 || i % 101 == 0) {
        for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, FILE[i] ^ 0x55] {
            let mut damaged = FILE.to_vec();
            damaged[i] = value;
            use_it(&damaged);
        }
    }
    for len in (0..=FILE.len()).filter(|&len| len < 0x4200 || len % 53 == 0) {
        use_it(&FILE[..len]);
    }
}
