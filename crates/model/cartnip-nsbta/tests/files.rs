//! `texture.nsbta` and `texture_one.nsbta` are synthetic, written by `tools/make_fixtures.py`; what
//! Nds4j (commit d6d1148) reads from them, at every frame up to the last multiple of 4 (and the
//! rotations only at the multiples of 4), is in the `.dump` files, and we have to read the same.
//! Not compared with anything independent: the frames after that multiple, and the blending of
//! two rotations.

mod dump;

use cartnip_core::{Confidence, Error, Format, Probe};
use cartnip_nsbta::{Nsbta, NsbtaExt};

const FILE: &[u8] = include_bytes!("../../../../testdata/texture.nsbta");
const ONE: &[u8] = include_bytes!("../../../../testdata/texture_one.nsbta");

#[test]
fn values_match_what_nds4j_reads() {
    for (file, expected) in [
        (
            FILE,
            include_str!("../../../../testdata/texture.nsbta.dump"),
        ),
        (
            ONE,
            include_str!("../../../../testdata/texture_one.nsbta.dump"),
        ),
    ] {
        let ours = dump::dump(file).unwrap();
        assert_eq!(ours.lines().count(), expected.lines().count());
        for (ours, theirs) in ours.lines().zip(expected.lines()) {
            let (ours, theirs): (Vec<_>, Vec<_>) =
                (ours.split(' ').collect(), theirs.split(' ').collect());
            assert_eq!(ours.len(), theirs.len(), "{ours:?} {theirs:?}");
            for (a, b) in ours.iter().zip(&theirs) {
                match (a.parse::<f32>(), b.parse::<f32>()) {
                    (Ok(a), Ok(b)) => assert!((a - b).abs() < 1e-3, "{ours:?} {theirs:?}"),
                    _ => assert_eq!(a, b),
                }
            }
        }
    }
}

#[test]
fn parts_of_an_animation() {
    let file = FILE.as_nsbta().unwrap();
    let animations: Vec<_> = file.animations().unwrap().map(Result::unwrap).collect();
    let names: Vec<_> = animations.iter().map(|a| a.name()).collect();
    let names: Vec<_> = names.iter().map(|n| n.to_str().unwrap()).collect();
    assert_eq!(names, ["scroll", "spin", "still"]);
    assert_eq!(
        animations.iter().map(|a| a.frames()).collect::<Vec<_>>(),
        [13, 1, 0]
    );
    let materials: Vec<_> = animations[0].materials().map(Result::unwrap).collect();
    assert_eq!(materials.len(), 2);
    assert_eq!(materials[0].name.to_str(), Some("water"));
    assert_eq!(materials[0].translation[1].constant_value(), Some(-0.75));
    assert_eq!(materials[0].scale[0].steps().unwrap().count(), 13);
    // Steps of 2 and 4 store fewer values, and a rotation too.
    assert_eq!(materials[1].scale[0].constant_value(), Some(1.25));
    assert_eq!(materials[1].translation[0].steps().unwrap().count(), 4);
    assert_eq!(materials[1].rotation.steps().unwrap().count(), 7);
    // A constant rotation is a sine and a cosine.
    let spin = animations[1].materials().next().unwrap().unwrap();
    let [sin, cos] = spin.rotation.at(7).unwrap();
    assert!((sin - 0.5).abs() < 1e-3 && (cos - 0.866).abs() < 1e-3);
    // With no frames there is nothing to sample but constants.
    let rock = animations[2].materials().next().unwrap().unwrap();
    assert_eq!(rock.scale[0].at(0).unwrap(), 2.0);
    assert!(rock.rotation.at(0).is_ok());
    // Between stored values the rotation is a straight line, and it holds after the last frame.
    let (a, b) = (
        materials[1].rotation.at(4).unwrap(),
        materials[1].rotation.at(6).unwrap(),
    );
    let middle = materials[1].rotation.at(5).unwrap();
    assert!((middle[0] - (a[0] + b[0]) / 2.0).abs() < 1e-6);
    assert_eq!(
        materials[1].rotation.at(12),
        materials[1].rotation.at(60000)
    );
}

#[test]
fn other_files_are_rejected() {
    assert!(matches!(
        (&FILE[..0]).as_nsbta().unwrap_err(),
        Error::OutOfBounds { .. }
    ));
    assert!(matches!(
        include_bytes!("../../../../testdata/model.nsbmd")[..]
            .as_nsbta()
            .unwrap_err(),
        Error::BadMagic { .. }
    ));
    assert_eq!(Nsbta::probe(&FILE), Confidence::Certain);
    assert_eq!(Nsbta::probe(&&FILE[..30]), Confidence::Likely);
    assert_eq!(Nsbta::probe(&&b"BMD0"[..]), Confidence::No);
    assert!(Nsbta::parse(FILE).is_ok());
}

/// Reads everything the crate offers. Errors are fine, panics are not.
fn use_it(data: &[u8]) {
    let Ok(file) = data.as_nsbta() else { return };
    let Ok(animations) = file.animations() else {
        return;
    };
    assert!(animations.len() <= 255);
    for animation in animations.filter_map(Result::ok) {
        let last = animation.frames().saturating_sub(1);
        assert!(animation.materials().len() <= 255);
        for material in animation.materials().filter_map(Result::ok) {
            for frame in [0, 1, 2, 3, last, u16::MAX] {
                for curve in material.scale.iter().chain(&material.translation) {
                    let _ = curve.at(frame);
                }
                let _ = material.rotation.at(frame);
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
