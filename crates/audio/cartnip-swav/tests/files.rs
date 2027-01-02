//! The ADPCM and the fields come from audioop and ndspy, see `tools/make_fixtures.py`.

use cartnip_core::Error;
use cartnip_swav::{Encoding, SwavExt};

const SWAR: &[u8] = include_bytes!("../../../../testdata/waves.swar");
const FIELDS: &str = include_str!("../../../../testdata/waves.fields");

fn samples(bytes: &[u8]) -> Vec<i16> {
    bytes
        .chunks(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect()
}

/// The samples of the archive, each from its own offset to the end of the file.
fn waves() -> Vec<&'static [u8]> {
    let word = |at: usize| u32::from_le_bytes(SWAR[at..at + 4].try_into().unwrap()) as usize;
    (0..word(0x38))
        .map(|i| &SWAR[word(0x3C + i * 4)..])
        .collect()
}

#[test]
fn adpcm_matches_audioop() {
    // Starts from a state other than zero, and steps all over the table.
    let stored = include_bytes!("../../../../testdata/adpcm.bin");
    let expected = samples(include_bytes!("../../../../testdata/adpcm.pcm"));
    // Headerless, as in a SWAR: 12 bytes of fields, then the samples.
    let mut wave = vec![2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    wave.extend_from_slice(stored);
    wave[8..12].copy_from_slice(&(stored.len() as u32 / 4).to_le_bytes());
    let wave = wave.as_swav().unwrap();
    assert_eq!(wave.encoding(), Encoding::Adpcm);
    assert_eq!(wave.decode().unwrap(), expected);
}

#[test]
fn adpcm_from_the_archive_matches_audioop() {
    let expected = samples(include_bytes!("../../../../testdata/wave.pcm"));
    assert_eq!(waves()[0].as_swav().unwrap().decode().unwrap(), expected);
}

#[test]
fn fields_match_what_ndspy_reads() {
    let waves = waves();
    assert_eq!(FIELDS.lines().count(), waves.len());
    for (line, data) in FIELDS.lines().zip(waves) {
        let f: Vec<u32> = line.split(' ').map(|n| n.parse().unwrap()).collect();
        let (kind, looped, rate, loop_words, total_words) = (f[0], f[1], f[2], f[3], f[4]);
        let wave = data.as_swav().unwrap();
        let encoding = [Encoding::Pcm8, Encoding::Pcm16, Encoding::Adpcm][kind as usize];
        assert_eq!(wave.encoding(), encoding);
        assert_eq!(u32::from(wave.sample_rate()), rate);
        assert_eq!(wave.data().len() as u32, total_words * 4);
        // PCM8 has 4 samples to a word, PCM16 2, and ADPCM 8 after the first word.
        let unit = match encoding {
            Encoding::Pcm8 => 4,
            Encoding::Pcm16 => 2,
            Encoding::Adpcm => 8,
            _ => unreachable!("the file has only three encodings"),
        };
        let first = if encoding == Encoding::Adpcm { 1 } else { 0 };
        let expected = (looped == 1).then(|| (loop_words - first) as usize * unit);
        assert_eq!(wave.loop_start(), expected);
    }
}

#[test]
fn pcm_is_copied_or_widened() {
    let waves = waves();
    // The ramp that make_fixtures.py stores, which the ADPCM wave only approximates.
    let ramp: Vec<i16> = (0..400)
        .map(|i| (9000.0 * ((i * 37 % 200) as f64 / 100.0 - 1.0)) as i16)
        .collect();
    assert_eq!(waves[1].as_swav().unwrap().decode().unwrap(), ramp);
    // The PCM8 wave is the low bytes of the first 148 of those samples.
    let expected: Vec<i16> = ramp[..148]
        .iter()
        .map(|&v| i16::from(v as u8 as i8) << 8)
        .collect();
    assert_eq!(waves[2].as_swav().unwrap().decode().unwrap(), expected);
}

/// Errors are fine; panics are not, and neither is more output than the bytes can hold.
fn check(data: &[u8]) {
    if let Ok(wave) = data.as_swav() {
        let _ = wave.loop_start();
        if let Ok(out) = wave.decode() {
            assert!(out.len() <= wave.data().len() * 2);
        }
    }
}

#[test]
fn damaged_and_cut_samples_never_panic() {
    for wave in waves() {
        // Only the sample itself, so each byte of it is tried, not the ones after it.
        let size = wave.as_swav().unwrap().data().len() + 12;
        let wave = &wave[..size];
        for end in 0..size {
            assert!(wave[..end].as_swav().is_err());
        }
        let mut data = wave.to_vec();
        for at in 0..data.len() {
            for value in [0, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
                let original = std::mem::replace(&mut data[at], value);
                check(&data);
                data[at] = original;
            }
        }
    }
}

#[test]
fn an_unknown_encoding_is_refused() {
    let mut wave = waves()[1][..12].to_vec();
    wave[0] = 3;
    assert!(matches!(wave.as_swav(), Err(Error::Invalid(_))));
}

#[test]
fn adpcm_without_a_decoder_state_is_an_error() {
    // No words at all: not even the 4-byte starting state.
    let wave = [2, 0, 0x40, 0x1F, 0, 0, 0, 0, 0, 0, 0, 0];
    assert!(matches!(wave.as_swav(), Err(Error::Invalid(_))));
    // Exactly the state and nothing to decode is fine, and decodes to nothing.
    let wave = [2, 0, 0x40, 0x1F, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
    assert!(wave.as_swav().unwrap().decode().unwrap().is_empty());
}

#[test]
fn pcm_of_no_words_decodes_to_nothing() {
    for code in [0, 1] {
        let wave = [code, 0, 0x40, 0x1F, 0, 0, 0, 0, 0, 0, 0, 0];
        assert!(wave.as_swav().unwrap().decode().unwrap().is_empty());
    }
}
