//! The expected samples come from vgmstream, see `tools/make_fixtures.py`.

use cartnip_dsp_adpcm::{encoded_len, Decoder, FRAME_LEN, FRAME_SAMPLES};

macro_rules! files {
    ($name:literal) => {
        (
            include_bytes!(concat!("../../../../testdata/", $name, ".dsp")).as_slice(),
            include_bytes!(concat!("../../../../testdata/", $name, ".dsp.pcm")).as_slice(),
        )
    };
}

/// The sample count, coefficients, history and frames of a `.dsp` file, and what they decode to.
fn load((file, pcm): (&'static [u8], &[u8])) -> (usize, Decoder, &'static [u8], Vec<i16>) {
    let word = |at: usize| i16::from_be_bytes([file[at], file[at + 1]]);
    let samples = u32::from_be_bytes(file[..4].try_into().unwrap()) as usize;
    let coefs = std::array::from_fn(|i| word(0x1C + i * 2));
    let decoder = Decoder::new(coefs, [word(0x40), word(0x42)]);
    let pcm = pcm
        .chunks(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    (samples, decoder, &file[0x60..], pcm)
}

#[test]
fn samples_match_vgmstream() {
    // "whole" is also what ffmpeg decodes: its coefficients leave nothing to round.
    for files in [files!("round"), files!("whole")] {
        let (samples, mut decoder, data, expected) = load(files);
        let mut out = Vec::new();
        decoder.decode(data, samples, &mut out).unwrap();
        assert_eq!(out, expected);
        assert_eq!(decoder.history(), [out[samples - 1], out[samples - 2]]);
    }
}

#[test]
fn decoding_in_pieces_gives_the_same_samples() {
    let (samples, mut decoder, data, expected) = load(files!("round"));
    let mut out = Vec::new();
    for (i, piece) in data.chunks(3 * FRAME_LEN).enumerate() {
        let count = (samples - i * 3 * FRAME_SAMPLES).min(3 * FRAME_SAMPLES);
        decoder.decode(piece, count, &mut out).unwrap();
    }
    assert_eq!(out, expected);
}

#[test]
fn cut_data_is_refused() {
    let (samples, decoder, data, _) = load(files!("round"));
    let needed = encoded_len(samples as u64) as usize;
    assert!(needed <= data.len());
    for end in 0..needed {
        let mut out = Vec::new();
        assert!(decoder
            .clone()
            .decode(&data[..end], samples, &mut out)
            .is_err());
        assert!(out.is_empty());
    }
}

#[test]
fn damaged_data_still_decodes() {
    // Any bytes are valid frames, so there is nothing to reject and nothing may panic.
    let (_, decoder, data, _) = load(files!("round"));
    let mut data = data[..4 * FRAME_LEN].to_vec();
    for at in 0..data.len() {
        for value in 0..=255 {
            let original = std::mem::replace(&mut data[at], value);
            let mut out = Vec::new();
            decoder
                .clone()
                .decode(&data, 4 * FRAME_SAMPLES, &mut out)
                .unwrap();
            assert_eq!(out.len(), 4 * FRAME_SAMPLES);
            data[at] = original;
        }
    }
}
