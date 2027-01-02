//! The models and the sound were read back by 3dstool's banner reader, see `tools/make_fixtures.py`.

use cartnip_cbmd::{Cbmd, CbmdExt, SLOTS};
use cartnip_core::Error;

const ONE: &[u8] = include_bytes!("../../../../testdata/one.cbmd");
const MANY: &[u8] = include_bytes!("../../../../testdata/many.cbmd");
const SILENT: &[u8] = include_bytes!("../../../../testdata/silent.cbmd");
const SOUND: &[u8] = include_bytes!("../../../../testdata/mono.bcwav");

macro_rules! model {
    ($name:literal, $slot:literal) => {
        (
            $slot,
            include_bytes!(concat!("../../../../testdata/", $name, ".", $slot)).as_slice(),
        )
    };
}

/// A file, the models it has (slot and bytes) and its sound.
type Case<'a> = (&'a [u8], Vec<(usize, &'a [u8])>, &'a [u8]);

fn models_of(font: &Cbmd<&[u8]>) -> Vec<(usize, Vec<u8>)> {
    font.slots()
        .map(|slot| {
            let blob = font.model(slot).unwrap().unwrap();
            (slot, cartnip_lz11::decompress(blob).unwrap())
        })
        .collect()
}

#[test]
fn models_and_sound_match_3dstool() {
    let files: [Case; 3] = [
        (ONE, vec![model!("one.cbmd", 0)], SOUND),
        (
            MANY,
            vec![
                model!("many.cbmd", 0),
                model!("many.cbmd", 3),
                model!("many.cbmd", 9),
                model!("many.cbmd", 30),
            ],
            SOUND,
        ),
        (
            SILENT,
            vec![model!("silent.cbmd", 0), model!("silent.cbmd", 16)],
            b"",
        ),
    ];
    for (data, models, sound) in files {
        let banner = data.as_cbmd().unwrap();
        let got = models_of(&banner);
        assert_eq!(got.len(), models.len());
        for ((slot, model), (expected_slot, expected)) in got.iter().zip(models) {
            assert_eq!((*slot, model.as_slice()), (expected_slot, expected));
        }
        let sound_got = banner.sound().unwrap();
        match (sound_got, sound.is_empty()) {
            (None, true) => {}
            (Some(bytes), false) => assert_eq!(bytes, sound),
            _ => panic!("sound"),
        }
    }
}

#[test]
fn slots_without_a_model_and_slots_out_of_range() {
    let banner = MANY.as_cbmd().unwrap();
    assert_eq!(banner.slots().collect::<Vec<_>>(), [0, 3, 9, 30]);
    assert_eq!(banner.model(1).unwrap(), None);
    assert_eq!(banner.model(SLOTS), Err(Error::Invalid("no such slot")));
    assert_eq!(
        banner.model(usize::MAX),
        Err(Error::Invalid("no such slot"))
    );
}

#[test]
fn a_model_goes_to_the_next_offset_that_is_higher() {
    // In `many.cbmd` slot 9 is written first, then 0, 30, then 3: the order in the file is 9, 0, 30, 3.
    let banner = MANY.as_cbmd().unwrap();
    let at =
        |slot: usize| u32::from_le_bytes(MANY[8 + slot * 4..12 + slot * 4].try_into().unwrap());
    let sound = u32::from_le_bytes(MANY[0x84..0x88].try_into().unwrap());
    let mut ends = [(9, at(0)), (0, at(30)), (30, at(3)), (3, sound)];
    ends.sort();
    for (slot, end) in ends {
        let blob = banner.model(slot).unwrap().unwrap();
        assert_eq!(blob.len() as u32, end - at(slot), "slot {slot}");
    }
}

/// Errors are fine; panics are not.
fn check(data: &[u8]) {
    let Ok(banner) = data.as_cbmd() else { return };
    let _ = banner.sound();
    for slot in 0..=SLOTS {
        let _ = banner.model(slot);
    }
    assert!(banner.slots().count() <= SLOTS);
}

#[test]
fn damaged_and_cut_files_never_panic() {
    for file in [ONE, MANY, SILENT] {
        for end in 0..0x88 {
            assert!(file[..end].as_cbmd().is_err(), "cut at {end}");
        }
        // A cut after the header only shortens the sound, or a model, which is an error or not.
        for end in 0x88..file.len() {
            check(&file[..end]);
        }
        let mut data = file.to_vec();
        for at in 0..data.len().min(0x200) {
            for value in [0, 1, 0x7F, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
                let original = std::mem::replace(&mut data[at], value);
                check(&data);
                data[at] = original;
            }
        }
    }
}

/// Two extreme words at once: a check on one field can hide what another one does.
#[test]
fn two_extreme_words_at_once_never_panic() {
    for file in [ONE, MANY, SILENT] {
        let mut data = file.to_vec();
        for a in (0..0x88).step_by(4) {
            for b in (a + 4..0x88).step_by(4) {
                for value in [0x7FFF_FFFF_u32, u32::MAX] {
                    data[a..a + 4].copy_from_slice(&value.to_le_bytes());
                    data[b..b + 4].copy_from_slice(&value.to_le_bytes());
                    check(&data);
                    data[a..a + 4].copy_from_slice(&file[a..a + 4]);
                    data[b..b + 4].copy_from_slice(&file[b..b + 4]);
                }
            }
        }
    }
}

#[test]
fn offsets_that_do_not_fit_are_invalid() {
    let word = |data: &mut Vec<u8>, at: usize, value: u32| {
        data[at..at + 4].copy_from_slice(&value.to_le_bytes())
    };
    // A sound after the end of the file, and inside the header.
    let mut data = ONE.to_vec();
    word(&mut data, 0x84, ONE.len() as u32 + 1);
    assert_eq!(data.as_cbmd().err(), Some(Error::Invalid("sound offset")));
    word(&mut data, 0x84, 0x80);
    assert_eq!(data.as_cbmd().err(), Some(Error::Invalid("sound offset")));
    // A model inside the header, and at the sound (so that it would have no bytes).
    let mut data = ONE.to_vec();
    word(&mut data, 12, 0x40);
    assert_eq!(data.as_cbmd().err(), Some(Error::Invalid("model offset")));
    let sound = u32::from_le_bytes(ONE[0x84..0x88].try_into().unwrap());
    word(&mut data, 12, sound);
    assert_eq!(data.as_cbmd().err(), Some(Error::Invalid("model offset")));
    // The last byte of a sound is not needed for the header checks.
    assert!(SILENT.as_cbmd().unwrap().sound().unwrap().is_none());
    assert!(b"CBMD".as_cbmd().is_err());
}
