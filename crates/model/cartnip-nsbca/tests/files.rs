//! `joints.nsbca` and `joints_two.nsbca` are synthetic, written by `tools/make_fixtures.py`; what
//! Nds4j (commit d6d1148) reads from them, at every frame up to the last multiple of 4, is in the
//! `.dump` files, and we have to read the same. Not compared with anything independent: the frames
//! after that multiple, where Nds4j does not read the values as they are stored, and a part
//! that is kept as the model has it, which no real file uses.

mod dump;

use cartnip_core::{Confidence, Error, Format, Probe};
use cartnip_nsbca::{Channel, Nsbca, NsbcaExt};

const FILE: &[u8] = include_bytes!("../../../../testdata/joints.nsbca");
const TWO: &[u8] = include_bytes!("../../../../testdata/joints_two.nsbca");

#[test]
fn values_match_what_nds4j_reads() {
    for (file, expected) in [
        (
            FILE,
            &include_bytes!("../../../../testdata/joints.nsbca.dump")[..],
        ),
        (
            TWO,
            &include_bytes!("../../../../testdata/joints_two.nsbca.dump")[..],
        ),
    ] {
        let ours = dump::dump(file).unwrap();
        assert_eq!(
            ours.lines().count(),
            std::str::from_utf8(expected).unwrap().lines().count()
        );
        for (ours, theirs) in ours
            .lines()
            .zip(std::str::from_utf8(expected).unwrap().lines())
        {
            let (ours, theirs): (Vec<_>, Vec<_>) =
                (ours.split(' ').collect(), theirs.split(' ').collect());
            assert_eq!(ours.len(), theirs.len(), "{ours:?} {theirs:?}");
            for (a, b) in ours.iter().zip(&theirs) {
                match (a.parse::<f32>(), b.parse::<f32>()) {
                    (Ok(a), Ok(b)) => assert!((a - b).abs() < 1.5e-5, "{ours:?} {theirs:?}"),
                    _ => assert_eq!(a, b),
                }
            }
        }
    }
}

#[test]
fn parts_of_an_animation() {
    let file = FILE.as_nsbca().unwrap();
    let animations: Vec<_> = file.animations().unwrap().map(Result::unwrap).collect();
    let names: Vec<_> = animations.iter().map(|a| a.name()).collect();
    let names: Vec<_> = names.iter().map(|n| n.to_str().unwrap()).collect();
    assert_eq!(names, ["walk", "exact", "one", "none"]);
    assert_eq!(
        animations.iter().map(|a| a.frames()).collect::<Vec<_>>(),
        [11, 9, 1, 0]
    );
    let tracks: Vec<_> = animations[0].tracks().map(Result::unwrap).collect();
    // The node is its own number, not the place of the track.
    assert_eq!(
        tracks.iter().map(|t| t.node).collect::<Vec<_>>(),
        [0, 1, 2, 7, 3]
    );
    let Channel::Animated(t) = &tracks[0].translation else {
        panic!()
    };
    assert_eq!(t[1].constant_value(), Some(1.5));
    assert_eq!(t[0].constant_value(), None);
    assert_eq!(t[0].steps().unwrap().count(), 11);
    assert_eq!(t[2].steps().unwrap().count(), 6);
    assert!(matches!(tracks[1].translation, Channel::Identity));
    assert!(matches!(tracks[1].scale, Channel::Identity));
    assert!(matches!(tracks[2].scale, Channel::Bind));
    assert!(matches!(tracks[3].translation, Channel::Bind));
    assert!(matches!(tracks[3].rotation, Channel::Identity));
    // Every frame of the last stretch is stored, and what follows the last frame holds it.
    let Channel::Animated(s) = &tracks[3].scale else {
        panic!()
    };
    assert_eq!(s[1].at(3).unwrap(), 0.5);
    assert_eq!(s[2].at(10).unwrap(), s[2].at(500).unwrap());
    // A constant rotation is the same at every frame.
    let Channel::Animated(r) = &tracks[2].rotation else {
        panic!()
    };
    assert_eq!(r.steps(), None);
    assert_eq!(r.at(0).unwrap(), r.at(9).unwrap());
    // An animation without frames has nothing to sample, but constants.
    let none: Vec<_> = animations[3].tracks().map(Result::unwrap).collect();
    assert_eq!(none.len(), 2);
    assert!(matches!(none[0].translation, Channel::Bind));
}

#[test]
fn values_between_steps_are_straight_lines() {
    let file = FILE.as_nsbca().unwrap();
    let walk = file.animations().unwrap().next().unwrap().unwrap();
    let track = walk.tracks().next().unwrap().unwrap();
    let Channel::Animated(t) = &track.translation else {
        panic!()
    };
    // z is stored every 2 frames for 11 frames: 0, 2, 4, 6, 8, then 9 and 10.
    let at = |frame| t[2].at(frame).unwrap();
    assert!((at(1) - (at(0) + at(2)) / 2.0).abs() < 1e-6);
    assert!((at(7) - (at(6) + at(8)) / 2.0).abs() < 1e-6);
    assert_ne!(at(9), at(8));
}

#[test]
fn other_files_are_rejected() {
    assert!(matches!(
        (&FILE[..0]).as_nsbca().unwrap_err(),
        Error::OutOfBounds { .. }
    ));
    assert!(matches!(
        include_bytes!("../../../../testdata/model.nsbmd")[..]
            .as_nsbca()
            .unwrap_err(),
        Error::BadMagic { .. }
    ));
    assert_eq!(Nsbca::probe(&FILE), Confidence::Certain);
    assert_eq!(Nsbca::probe(&&FILE[..30]), Confidence::Likely);
    assert_eq!(Nsbca::probe(&&b"BMD0"[..]), Confidence::No);
    assert!(Nsbca::parse(FILE).is_ok());
}

/// Reads everything the crate offers. Errors are fine, panics are not.
fn use_it(data: &[u8]) {
    let Ok(file) = data.as_nsbca() else { return };
    let Ok(animations) = file.animations() else {
        return;
    };
    assert!(animations.len() <= 255);
    for animation in animations.filter_map(Result::ok) {
        let last = animation.frames().saturating_sub(1);
        for track in animation.tracks().filter_map(Result::ok) {
            for frame in [0, 1, 2, 3, last, u16::MAX] {
                for part in [&track.translation, &track.scale] {
                    if let Channel::Animated(curves) = part {
                        for curve in curves {
                            let _ = curve.at(frame);
                        }
                    }
                }
                if let Channel::Animated(rotation) = &track.rotation {
                    let _ = rotation.at(frame);
                }
            }
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for file in [FILE, TWO] {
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
