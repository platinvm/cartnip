//! `visibility.nsbva` and `visibility_one.nsbva` are synthetic, written by `tools/make_fixtures.py`;
//! what Nds4j (commit d6d1148) reads from them is in their `.dump`, and we have to read the same.
//! They have animations whose bits fill their last word, leave it part empty, and are a single
//! bit. Not compared with anything independent: nothing else reads this format.

mod dump;

use cartnip_core::{Confidence, Error, Format, Probe};
use cartnip_nsbva::{Nsbva, NsbvaExt};

const FILE: &[u8] = include_bytes!("../../../../testdata/visibility.nsbva");
const OTHER: &[u8] = include_bytes!("../../../../testdata/visibility_one.nsbva");

#[test]
fn bits_match_what_nds4j_reads() {
    let expected = include_str!("../../../../testdata/visibility.nsbva.dump");
    assert_eq!(dump::dump(FILE).unwrap(), expected);
    let expected = include_str!("../../../../testdata/visibility_one.nsbva.dump");
    assert_eq!(dump::dump(OTHER).unwrap(), expected);
}

#[test]
fn parts_of_an_animation() {
    let file = FILE.as_nsbva().unwrap();
    let animations: Vec<_> = file.animations().unwrap().map(Result::unwrap).collect();
    assert_eq!(animations.len(), 2);
    assert_eq!(animations[0].name().to_str(), Some("eyes"));
    assert_eq!((animations[0].frames(), animations[0].nodes()), (7, 5));
    assert!(animations[0].is_visible(0, 0).unwrap());
    assert!(!animations[0].is_visible(4, 0).unwrap());
    // After the last frame it holds what it is there.
    for node in 0..5 {
        assert_eq!(
            animations[0].is_visible(node, 6).unwrap(),
            animations[0].is_visible(node, u16::MAX).unwrap()
        );
    }
    assert!(matches!(
        animations[0].is_visible(5, 0).unwrap_err(),
        Error::Invalid(_)
    ));
}

#[test]
fn other_files_are_rejected() {
    assert!(matches!(
        (&FILE[..0]).as_nsbva().unwrap_err(),
        Error::OutOfBounds { .. }
    ));
    assert!(matches!(
        include_bytes!("../../../../testdata/model.nsbmd")[..]
            .as_nsbva()
            .unwrap_err(),
        Error::BadMagic { .. }
    ));
    assert_eq!(Nsbva::probe(&FILE), Confidence::Certain);
    assert_eq!(Nsbva::probe(&&FILE[..30]), Confidence::Likely);
    assert_eq!(Nsbva::probe(&&b"BMA0"[..]), Confidence::No);
    assert!(Nsbva::parse(FILE).is_ok());
}

#[test]
fn bits_that_are_not_there_are_an_error() {
    // Say that the first animation has a million frames: its bits would run out of the file.
    let mut big = FILE.to_vec();
    let at = big.windows(4).position(|w| w == b"V\0AV").unwrap();
    big[at + 4..at + 6].copy_from_slice(&u16::MAX.to_le_bytes());
    let file = big.as_nsbva().unwrap();
    assert!(file.animations().unwrap().next().unwrap().is_err());
}

/// Reads everything the crate offers. Errors are fine, panics are not.
fn use_it(data: &[u8]) {
    let Ok(file) = data.as_nsbva() else { return };
    let Ok(animations) = file.animations() else {
        return;
    };
    assert!(animations.len() <= 255);
    for animation in animations.filter_map(Result::ok) {
        let nodes = animation.nodes();
        for node in [0, 1, 4, 36, nodes.saturating_sub(1), nodes, u16::MAX] {
            for frame in [0, 1, 6, 39, animation.frames(), u16::MAX] {
                let _ = animation.is_visible(node, frame);
            }
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for file in [FILE, OTHER] {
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
    for file in [FILE, OTHER] {
        // Every word, and the halves of the words at the start of the file and of an animation.
        let mut words: Vec<_> = (0..file.len() - 3).step_by(4).collect();
        words.extend((2..0x80.min(file.len() - 3)).step_by(4));
        let mut damaged = file.to_vec();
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
                    damaged[i..i + 4].copy_from_slice(&file[i..i + 4]);
                    damaged[j..j + 4].copy_from_slice(&file[j..j + 4]);
                }
            }
        }
    }
}
