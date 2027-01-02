//! The expected samples and header fields come from vgmstream, see `tools/make_fixtures.py`.

use cartnip_bcwav::{BcwavExt, Context, Encoding};
use cartnip_core::Error;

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
    file!("mono.bcwav"),
    file!("stereo.bcwav"),
    file!("pcm8.bcwav"),
    file!("pcm16.bcwav"),
];
const FIELDS: &str = include_str!("../../../../testdata/bcwav.fields");

/// One channel out of interleaved 16-bit samples.
fn channel(pcm: &[u8], channel: u32, channels: u32) -> Vec<i16> {
    pcm.chunks(2)
        .skip(channel as usize)
        .step_by(channels as usize)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect()
}

#[test]
fn samples_match_vgmstream() {
    for (name, data, pcm) in FILES {
        let sound = data.as_bcwav().unwrap();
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
        let sound = data.as_bcwav().unwrap();
        let looped = sound.loop_start().map_or(-1, i64::from);
        let fields = format!(
            "{name} {} {} {} {looped}",
            sound.sample_rate(),
            sound.channel_count(),
            sound.sample_count(),
        );
        assert_eq!(fields, line);
    }
    let encodings = FILES.map(|(_, data, _)| data.as_bcwav().unwrap().encoding());
    use Encoding::{DspAdpcm, Pcm16, Pcm8};
    assert_eq!(encodings, [DspAdpcm, DspAdpcm, Pcm8, Pcm16]);
}

#[test]
fn channels_are_stored_one_after_the_other() {
    let sound = FILES[2].1.as_bcwav().unwrap();
    let (first, second) = (
        sound.channel_data(0).unwrap(),
        sound.channel_data(1).unwrap(),
    );
    assert_eq!((first.len(), second.len()), (77, 77));
    assert_ne!(first, second);
    assert!(sound.channel_data(2).is_err());
}

#[test]
fn contexts_are_read() {
    // Values that only this crate and the script agree on: the decoders do not use them.
    let sound = FILES[1].1.as_bcwav().unwrap();
    for c in 0..2 {
        let adpcm = sound.adpcm(c).unwrap();
        let first = sound.channel_data(c).unwrap()[0];
        assert_eq!(adpcm.start.predictor_scale, first);
        assert_eq!(adpcm.start.history, [0, 0]);
        let after = Context {
            predictor_scale: 0x21,
            history: [100 + c as i16, -200 - c as i16],
        };
        assert_eq!(adpcm.loop_start, after);
    }
    assert!(FILES[2].1.as_bcwav().unwrap().adpcm(0).is_err());
    assert!(sound.adpcm(2).is_err());
}

/// Errors are fine; panics are not, and neither is more output than the file can hold.
fn check(data: &[u8]) {
    let Ok(sound) = data.as_bcwav() else { return };
    // The first channels and the last one: there can be billions.
    for c in [0, 1, 2, sound.channel_count().wrapping_sub(1)] {
        let _ = sound.adpcm(c);
        let _ = sound.channel_data(c);
        if let Ok(out) = sound.decode(c) {
            assert!(out.len() <= data.len() * 2);
        }
    }
}

#[test]
fn damaged_and_cut_files_never_panic() {
    for (name, file, _) in FILES {
        for end in 0..file.len() {
            assert!(file[..end].as_bcwav().is_err(), "{name} cut at {end}");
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

/// Two extreme words at once: a check on one field can hide what another one does.
#[test]
fn two_extreme_words_at_once_never_panic() {
    for (name, file, _) in FILES {
        // The headers, the channel table and the entries are all in the first 0x100 bytes.
        let words = (0..file.len().min(0x100) - 3)
            .step_by(4)
            .collect::<Vec<_>>();
        let mut data = file.to_vec();
        for (i, &a) in words.iter().enumerate() {
            for &b in &words[i + 1..] {
                for value in [0x7FFF_FFFF_u32, u32::MAX] {
                    data[a..a + 4].copy_from_slice(&value.to_le_bytes());
                    data[b..b + 4].copy_from_slice(&value.to_le_bytes());
                    check(&data);
                    data[a..a + 4].copy_from_slice(&file[a..a + 4]);
                    data[b..b + 4].copy_from_slice(&file[b..b + 4]);
                }
            }
        }
        assert_eq!(data, file, "{name}");
    }
}

#[test]
fn an_unknown_encoding_is_invalid() {
    let mut data = FILES[0].1.to_vec();
    let info = data.windows(4).position(|w| w == b"INFO").unwrap();
    data[info + 8] = 9;
    assert_eq!(
        data.as_bcwav().err(),
        Some(Error::Invalid("sample encoding"))
    );
}

#[test]
fn a_big_endian_file_is_unsupported() {
    let mut data = FILES[0].1.to_vec();
    data[4..6].copy_from_slice(&[0xFE, 0xFF]);
    assert_eq!(
        data.as_bcwav().err(),
        Some(Error::Unsupported("big-endian"))
    );
    data[4..6].copy_from_slice(&[1, 2]);
    assert_eq!(
        data.as_bcwav().err(),
        Some(Error::Invalid("byte order mark"))
    );
}

#[test]
fn trailing_bytes_after_the_declared_size_are_ignored() {
    let (_, file, pcm) = FILES[0];
    let mut data = file.to_vec();
    data.extend_from_slice(&[0xAA; 100]);
    assert_eq!(
        data.as_bcwav().unwrap().decode(0).unwrap(),
        channel(pcm, 0, 1)
    );
}

#[test]
fn a_sound_that_is_not_a_whole_file_is_an_error() {
    let mut data = FILES[0].1.to_vec();
    data.truncate(data.len() - 1);
    assert!(data.as_bcwav().is_err());
    assert!(b"CWAV".as_bcwav().is_err());
}
