//! `colors.nsbma` and `colors_long.nsbma` are synthetic, written by `tools/make_fixtures.py`; what
//! Nds4j (commit d6d1148) reads from `colors.nsbma` is in its `.dump`, and we have to read the
//! same. Nds4j counts the frames of a channel in 8 bits (the count modulo 256: 44 of the 300 frames
//! of `colors_long.nsbma`) and repeats the last value it read: for that file we compare those 44
//! values with it, and all 300 with `colors_long.nsbma.values`, which is what the script put in
//! and not from any reader, so that part of the test only shows that we read back what the same
//! author wrote (the 13-bit count itself is supported by the real files, see the pull request).
//! Not compared with anything independent: which channel is which (Nds4j has the same order),
//! and steps above 1.

mod dump;

use cartnip_core::{Confidence, Error, Format, Probe};
use cartnip_nsbma::{Bgr555, Nsbma, NsbmaExt};

const FILE: &[u8] = include_bytes!("../../../../testdata/colors.nsbma");
const LONG: &[u8] = include_bytes!("../../../../testdata/colors_long.nsbma");

#[test]
fn values_match_what_nds4j_reads() {
    let expected = include_str!("../../../../testdata/colors.nsbma.dump");
    assert_eq!(dump::dump(FILE).unwrap(), expected);
}

#[test]
fn long_animations_match_the_script_and_the_start_of_nds4j() {
    let ours = dump::dump(LONG).unwrap();
    assert_eq!(
        ours,
        include_str!("../../../../testdata/colors_long.nsbma.values")
    );
    let theirs = include_str!("../../../../testdata/colors_long.nsbma.dump");
    let first = |text: &str| -> Vec<String> {
        text.lines()
            .map(|line| line.split(' ').take(2 + 44).collect::<Vec<_>>().join(" "))
            .collect()
    };
    assert_eq!(first(&ours), first(theirs));
}

#[test]
fn parts_of_an_animation() {
    let file = FILE.as_nsbma().unwrap();
    let animations: Vec<_> = file.animations().unwrap().map(Result::unwrap).collect();
    assert_eq!(animations.len(), 2);
    assert_eq!(animations[0].name().to_str(), Some("glow"));
    assert_eq!(animations[0].frames(), 9);
    let materials: Vec<_> = animations[0].materials().map(Result::unwrap).collect();
    assert_eq!(materials.len(), 2);
    let lamp = &materials[0];
    assert_eq!(lamp.name.to_str(), Some("lamp"));
    assert_eq!(lamp.ambient.constant().map(|c| c < 1 << 15), Some(true));
    assert_eq!(lamp.specular.constant(), Some(0));
    assert_eq!(
        (
            lamp.diffuse.constant(),
            lamp.diffuse.len(),
            lamp.alpha.len()
        ),
        (None, 9, 9)
    );
    assert_eq!(materials[1].diffuse.color_at(3).unwrap(), Bgr555(0x7FFF));
    assert_eq!(materials[1].alpha.at(0).unwrap(), 31);
    // The alpha is not a colour, whether it is a constant or not.
    assert!(matches!(
        materials[1].alpha.color_at(0).unwrap_err(),
        Error::Invalid(_)
    ));
    assert!(matches!(
        lamp.alpha.color_at(0).unwrap_err(),
        Error::Invalid(_)
    ));
    // After the last frame it holds what it is there.
    assert_eq!(lamp.alpha.at(8).unwrap(), lamp.alpha.at(u16::MAX).unwrap());
    assert_eq!(lamp.emission.at(100).unwrap(), lamp.emission.at(8).unwrap());
    // The value that was stored is the colour, which has no top bit.
    let raw = lamp.diffuse.at(2).unwrap();
    assert_eq!(lamp.diffuse.color_at(2).unwrap(), Bgr555(raw & 0x7FFF));
}

#[test]
fn other_files_are_rejected() {
    assert!(matches!(
        (&FILE[..0]).as_nsbma().unwrap_err(),
        Error::OutOfBounds { .. }
    ));
    assert!(matches!(
        include_bytes!("../../../../testdata/model.nsbmd")[..]
            .as_nsbma()
            .unwrap_err(),
        Error::BadMagic { .. }
    ));
    assert_eq!(Nsbma::probe(&FILE), Confidence::Certain);
    assert_eq!(Nsbma::probe(&&FILE[..30]), Confidence::Likely);
    assert_eq!(Nsbma::probe(&&b"BMD0"[..]), Confidence::No);
    assert!(Nsbma::parse(FILE).is_ok());
}

#[test]
fn steps_are_refused() {
    // The diffuse colour of the first material is the first word that says 9 frames and is not
    // a constant. Its top bits are the step.
    let first = (0..FILE.len() - 3)
        .step_by(4)
        .find(|&i| u32::from_le_bytes(FILE[i..i + 4].try_into().unwrap()) >> 16 == 9)
        .expect("a channel of 9 frames");
    let mut stepped = FILE.to_vec();
    stepped[first + 3] |= 0x40;
    let file = stepped.as_nsbma().unwrap();
    let animation = file.animations().unwrap().next().unwrap().unwrap();
    assert!(matches!(
        animation.materials().next().unwrap().unwrap_err(),
        Error::Unsupported(_)
    ));
    assert!(FILE
        .as_nsbma()
        .unwrap()
        .animations()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .materials()
        .all(|m| m.is_ok()));
}

/// Reads everything the crate offers. Errors are fine, panics are not.
fn use_it(data: &[u8]) {
    let Ok(file) = data.as_nsbma() else { return };
    let Ok(animations) = file.animations() else {
        return;
    };
    assert!(animations.len() <= 255);
    for animation in animations.filter_map(Result::ok) {
        assert!(animation.materials().len() <= 255);
        for material in animation.materials().filter_map(Result::ok) {
            for channel in [
                &material.diffuse,
                &material.ambient,
                &material.specular,
                &material.emission,
                &material.alpha,
            ] {
                assert!(channel.len() <= 8191);
                for frame in [0, 1, 7, 8, 299, u16::MAX] {
                    let _ = (channel.at(frame), channel.color_at(frame));
                }
            }
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for file in [FILE, LONG] {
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
