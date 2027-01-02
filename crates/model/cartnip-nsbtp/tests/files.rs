//! `pattern.nsbtp` and `pattern_one.nsbtp` are synthetic, written by `tools/make_fixtures.py`; what
//! Nds4j (commit d6d1148) reads from them, the keyframes of each material with the names they stand
//! for and what it shows at the first 40 frames, at every 16th and at the last, is in the `.dump`
//! files, and we have to read the same. Not compared with anything independent: keyframes that are
//! out of order or share a frame, and indices that name no texture or palette.

mod dump;

use cartnip_core::{Confidence, Error, Format, Probe};
use cartnip_nsbtp::{Keyframe, Nsbtp, NsbtpExt};

const FILE: &[u8] = include_bytes!("../../../../testdata/pattern.nsbtp");
const ONE: &[u8] = include_bytes!("../../../../testdata/pattern_one.nsbtp");

#[test]
fn names_and_keyframes_match_what_nds4j_reads() {
    for (file, expected) in [
        (
            FILE,
            include_str!("../../../../testdata/pattern.nsbtp.dump"),
        ),
        (
            ONE,
            include_str!("../../../../testdata/pattern_one.nsbtp.dump"),
        ),
    ] {
        assert_eq!(dump::dump(file).unwrap(), expected);
    }
}

#[test]
fn parts_of_an_animation() {
    let file = FILE.as_nsbtp().unwrap();
    let animations: Vec<_> = file.animations().unwrap().map(Result::unwrap).collect();
    assert_eq!(animations.len(), 2);
    let blink = &animations[0];
    assert_eq!(blink.name().to_str(), Some("blink"));
    assert_eq!(
        (blink.frames(), blink.texture_count(), blink.palette_count()),
        (100, 3, 2)
    );
    assert_eq!(blink.texture_name(2).unwrap().to_str(), Some("eye_shut"));
    assert_eq!(blink.palette_name(1).unwrap().to_str(), Some("night"));
    assert!(blink.texture_name(3).is_err() && blink.palette_name(255).is_err());
    let materials: Vec<_> = blink.materials().map(Result::unwrap).collect();
    assert_eq!(materials.len(), 4);
    let tuple = |key: Keyframe| (key.frame, key.texture, key.palette);
    let shown = |key: Option<Keyframe>| key.map(tuple);
    let eyes = &materials[0];
    assert_eq!(eyes.len(), 6);
    assert_eq!(tuple(eyes.get(3).unwrap()), (40, 0, 1));
    assert!(eyes.get(6).is_err() && eyes.get(usize::MAX).is_err());
    // Each keyframe holds until the next one, and the first holds from the start.
    assert_eq!(shown(eyes.at(9).unwrap()), Some((0, 0, 0)));
    assert_eq!(shown(eyes.at(10).unwrap()), Some((10, 1, 0)));
    assert_eq!(shown(eyes.at(98).unwrap()), Some((41, 1, 1)));
    assert_eq!(shown(eyes.at(u16::MAX).unwrap()), Some((99, 2, 1)));
    assert_eq!(shown(materials[1].at(0).unwrap()), Some((5, 1, 1)));
    assert!(materials[2].is_empty() && materials[2].at(3).unwrap().is_none());
    assert_eq!(shown(materials[3].at(50).unwrap()), Some((0, 2, 1)));
}

#[test]
fn other_files_are_rejected() {
    assert!(matches!(
        (&FILE[..0]).as_nsbtp().unwrap_err(),
        Error::OutOfBounds { .. }
    ));
    assert!(matches!(
        include_bytes!("../../../../testdata/model.nsbmd")[..]
            .as_nsbtp()
            .unwrap_err(),
        Error::BadMagic { .. }
    ));
    assert_eq!(Nsbtp::probe(&FILE), Confidence::Certain);
    assert_eq!(Nsbtp::probe(&&FILE[..30]), Confidence::Likely);
    assert_eq!(Nsbtp::probe(&&b"BMD0"[..]), Confidence::No);
    assert!(Nsbtp::parse(FILE).is_ok());
}

/// Reads everything the crate offers. Errors are fine, panics are not.
fn use_it(data: &[u8]) {
    let Ok(file) = data.as_nsbtp() else { return };
    let Ok(animations) = file.animations() else {
        return;
    };
    assert!(animations.len() <= 255);
    for animation in animations.filter_map(Result::ok) {
        assert!(animation.texture_count() <= 255 && animation.palette_count() <= 255);
        for index in [0, 1, 254, 255] {
            let _ = (animation.texture_name(index), animation.palette_name(index));
        }
        assert!(animation.materials().len() <= 255);
        for material in animation.materials().filter_map(Result::ok) {
            assert!(material.len() <= usize::from(u16::MAX));
            for key in material.keyframes().filter_map(Result::ok) {
                let _ = (
                    animation.texture_name(key.texture),
                    animation.palette_name(key.palette),
                );
            }
            for frame in [0, 1, 50, u16::MAX] {
                let _ = material.at(frame);
            }
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for file in [FILE, ONE] {
        for i in 0..file.len() {
            for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, file[i] ^ 0x55] {
                let mut damaged = file.to_vec();
                damaged[i] = value;
                use_it(&damaged);
            }
        }
        for len in 0..=file.len() {
            use_it(&file[..len]);
        }
    }
}

/// Offsets, sizes and counts that are all large at once: one field each is not where the
/// arithmetic of a sum overflows.
#[test]
fn pairs_of_extreme_fields() {
    // Every word, and the halves of the words at the start of the file and of an animation.
    let mut words: Vec<_> = (0..FILE.len() - 3).step_by(4).collect();
    words.extend((2..0x80).step_by(4));
    let mut damaged = FILE.to_vec();
    for (n, &i) in words.iter().enumerate() {
        for &j in &words[n + 1..] {
            for (a, b) in [
                (u32::MAX, u32::MAX),
                (0x8000_0000, 0x7FFF_FFFF),
                (0xFFFF_0000, 0x0000_FFFF),
            ] {
                damaged[i..i + 4].copy_from_slice(&a.to_le_bytes());
                damaged[j..j + 4].copy_from_slice(&b.to_le_bytes());
                use_it(&damaged);
                damaged[i..i + 4].copy_from_slice(&FILE[i..i + 4]);
                damaged[j..j + 4].copy_from_slice(&FILE[j..j + 4]);
            }
        }
    }
}
