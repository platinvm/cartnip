//! The expected samples and header fields come from vgmstream, and for `whole.bcstm` also from
//! ffmpeg, see `tools/make_fixtures.py`.

use cartnip_bcstm::{BcstmExt, Context, Decoder, Encoding};

macro_rules! file {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!("../../../../testdata/", $name)).as_slice(),
            include_bytes!(concat!("../../../../testdata/", $name, ".pcm")).as_slice(),
        )
    };
}

const FILES: [(&str, &[u8], &[u8]); 4] = [
    file!("round.bcstm"),
    file!("whole.bcstm"),
    file!("pcm8.bcstm"),
    file!("pcm16.bcstm"),
];
const FIELDS: &str = include_str!("../../../../testdata/bcstm.fields");
const SEEKS: [&str; 2] = [
    include_str!("../../../../testdata/round.bcstm.seek"),
    include_str!("../../../../testdata/whole.bcstm.seek"),
];

/// One channel out of interleaved 16-bit samples.
fn channel(pcm: &[u8], channel: u8, channels: u8) -> Vec<i16> {
    pcm.chunks(2)
        .skip(channel.into())
        .step_by(channels.into())
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect()
}

#[test]
fn samples_match_vgmstream() {
    for (name, data, pcm) in FILES {
        let sound = data.as_bcstm().unwrap();
        let channels = sound.channel_count();
        for c in 0..channels {
            assert_eq!(
                sound.decode(c).unwrap(),
                channel(pcm, c, channels),
                "{name}"
            );
        }
        assert!(sound.decode(channels).is_err());
    }
}

#[test]
fn fields_match_what_vgmstream_reads() {
    assert_eq!(FIELDS.lines().count(), FILES.len());
    for (line, (name, data, _)) in FIELDS.lines().zip(FILES) {
        let sound = data.as_bcstm().unwrap();
        let looped = sound.loop_start().map_or(-1, i64::from);
        let fields = format!(
            "{name} {} {} {} {looped}",
            sound.sample_rate(),
            sound.channel_count(),
            sound.sample_count(),
        );
        assert_eq!(fields, line);
    }
    let encodings = FILES.map(|(_, data, _)| data.as_bcstm().unwrap().encoding());
    use Encoding::{DspAdpcm, Pcm16, Pcm8};
    assert_eq!(encodings, [DspAdpcm, DspAdpcm, Pcm8, Pcm16]);
}

#[test]
fn any_block_decodes_from_its_seek_entry() {
    for ((name, data, pcm), seeks) in FILES.into_iter().zip(SEEKS) {
        let sound = data.as_bcstm().unwrap();
        let mut seeks = seeks.lines();
        assert_eq!(sound.block_count(), 3);
        for block in 0..sound.block_count() {
            for c in 0..2 {
                let history = sound.seek_history(block, c).unwrap();
                assert_eq!(
                    format!("{} {}", history[0], history[1]),
                    seeks.next().unwrap()
                );
                let coefs = sound.adpcm(c).unwrap().coefs;
                let mut out = Vec::new();
                let samples = sound.samples_in_block(block).unwrap() as usize;
                Decoder::new(coefs, history)
                    .decode(sound.block(block, c).unwrap(), samples, &mut out)
                    .unwrap();
                let from = (block * sound.samples_per_block()) as usize;
                assert_eq!(out, channel(pcm, c, 2)[from..from + samples], "{name}");
            }
        }
        assert!(sound.seek_history(3, 0).is_err());
        assert!(sound.seek_history(0, 2).is_err());
        assert!(sound.block(3, 0).is_err());
        assert!(sound.block(0, 2).is_err());
    }
}

#[test]
fn contexts_are_read() {
    // Values that only this crate and the script agree on: the decoders do not use them.
    let (_, data, _) = FILES[0];
    let sound = data.as_bcstm().unwrap();
    for c in 0..2 {
        let adpcm = sound.adpcm(c).unwrap();
        assert_eq!(adpcm.start.predictor_scale, sound.block(0, c).unwrap()[0]);
        assert_eq!(adpcm.start.history, [0, 0]);
        let after = Context {
            predictor_scale: 0x21,
            history: [100 + i16::from(c), -200 - i16::from(c)],
        };
        assert_eq!(adpcm.loop_start, after);
    }
    assert!(FILES[2].1.as_bcstm().unwrap().adpcm(0).is_err());
}

/// Errors are fine; panics are not, and neither is more output than the file can hold.
fn check(data: &[u8]) {
    let Ok(sound) = data.as_bcstm() else { return };
    // The first channels and the last one: there can be 255.
    for c in [0, 1, 2, sound.channel_count() - 1] {
        let _ = sound.adpcm(c);
        for block in [0, 1, sound.block_count() - 1] {
            let _ = sound.block(block, c);
            let _ = sound.seek_history(block, c);
        }
        if let Ok(out) = sound.decode(c) {
            assert!(out.len() <= data.len() * 2);
        }
    }
}

#[test]
fn damaged_and_cut_files_never_panic() {
    for (name, file, _) in FILES {
        for end in 0..file.len() {
            assert!(file[..end].as_bcstm().is_err(), "{name} cut at {end}");
        }
        let mut data = file.to_vec();
        for at in 0..data.len() {
            for value in [0, 1, 0x7F, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
                let original = std::mem::replace(&mut data[at], value);
                check(&data);
                data[at] = original;
            }
        }
        // Whole words, for the counts and sizes.
        for at in (0..data.len() - 3).step_by(4) {
            for value in [0x7FFF_FFFF_u32, u32::MAX, 0x0001_0000] {
                let original: [u8; 4] = data[at..at + 4].try_into().unwrap();
                data[at..at + 4].copy_from_slice(&value.to_le_bytes());
                check(&data);
                data[at..at + 4].copy_from_slice(&original);
            }
        }
    }
}

#[test]
fn an_unknown_encoding_is_invalid() {
    let mut data = FILES[0].1.to_vec();
    let info = data.windows(4).position(|w| w == b"INFO").unwrap();
    let offset = u32::from_le_bytes(data[info + 12..info + 16].try_into().unwrap()) as usize;
    data[info + 8 + offset] = 9;
    assert_eq!(
        data.as_bcstm().err(),
        Some(cartnip_core::Error::Invalid("BCSTM sample encoding"))
    );
}
