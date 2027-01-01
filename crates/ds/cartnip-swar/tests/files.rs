//! `waves.swar` was written by ndspy, and `waves.fields` is what ndspy reads back from it. See
//! `tools/make_fixtures.py`.

use cartnip_swar::{Encoding, SwarExt};

const FILE: &[u8] = include_bytes!("../../../../testdata/waves.swar");
const FIELDS: &str = include_str!("../../../../testdata/waves.fields");
const ADPCM: &[u8] = include_bytes!("../../../../testdata/wave.pcm");

#[test]
fn samples_match_what_ndspy_reads() {
    let swar = FILE.as_swar().unwrap();
    assert_eq!(swar.len(), FIELDS.lines().count());
    assert!(!swar.is_empty());
    for (i, line) in FIELDS.lines().enumerate() {
        let f: Vec<u32> = line.split(' ').map(|n| n.parse().unwrap()).collect();
        let wave = swar.get(i).unwrap();
        let encoding = [Encoding::Pcm8, Encoding::Pcm16, Encoding::Adpcm][f[0] as usize];
        assert_eq!(wave.encoding(), encoding);
        assert_eq!(u32::from(wave.sample_rate()), f[2]);
        assert_eq!(wave.loop_start().is_some(), f[1] == 1);
        assert_eq!(wave.data().len() as u32, f[4] * 4);
    }
    let expected: Vec<i16> = ADPCM
        .chunks(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    assert_eq!(swar.get(0).unwrap().decode().unwrap(), expected);
    assert!(swar.get(swar.len()).is_err());
    assert!(swar.get(usize::MAX).is_err());
}

fn walk(data: &[u8]) {
    if let Ok(swar) = data.as_swar() {
        // A damaged count must not promise more samples than the file has room for.
        assert!(swar.len() * 4 + 0x3C <= data.len());
        for i in 0..swar.len() {
            if let Ok(wave) = swar.get(i) {
                let _ = wave.loop_start();
                if let Ok(out) = wave.decode() {
                    assert!(out.len() <= wave.data().len() * 2);
                }
            }
        }
    }
}

#[test]
fn damaged_and_cut_archives_never_panic() {
    let swar = FILE.as_swar().unwrap();
    let table = 0x3C + swar.len() * 4;
    for end in 0..table {
        assert!(FILE[..end].as_swar().is_err());
    }
    // A cut in the last sample, which ends the file or nearly so, cannot leave it readable.
    let last = swar.len() - 1;
    let end = FILE.len() - swar.get(last).unwrap().data().len();
    for end in table..end {
        if let Ok(cut) = FILE[..end].as_swar() {
            assert!(cut.get(last).is_err());
        }
    }
    let mut data = FILE.to_vec();
    for at in 0..data.len() {
        for value in [0, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
            let original = std::mem::replace(&mut data[at], value);
            walk(&data);
            data[at] = original;
        }
    }
    for end in table..FILE.len() {
        walk(&FILE[..end]);
    }
}
