//! `colors.rgb` was written by ndspy 4.2.0 (`ndspy.color.unpack255`), see `tools/make_fixtures.py`:
//! random colours, with and without bit 15, and the extremes. Not tried on real files: a palette
//! is plain bytes, and the only thing to get wrong is the expansion of the colours.

use cartnip_bgr555::{Bgr555, Palette};

const PAL: &[u8] = include_bytes!("../../../../testdata/colors.pal");
const RGB: &[u8] = include_bytes!("../../../../testdata/colors.rgb");

#[test]
fn expands_like_ndspy() {
    let palette = Palette::new(PAL);
    assert_eq!(palette.len() * 3, RGB.len());
    for (i, want) in RGB.chunks(3).enumerate() {
        assert_eq!(palette.get(i).unwrap().to_rgb8(), want, "colour {i}");
    }
    let all: Vec<[u8; 3]> = palette.colors().unwrap().map(Bgr555::to_rgb8).collect();
    assert!(all.iter().flatten().copied().eq(RGB.iter().copied()));
}

#[test]
fn every_length_and_index_is_an_error_or_a_colour() {
    for cut in 0..=PAL.len().min(64) {
        let palette = Palette::new(&PAL[..cut]);
        assert_eq!(palette.len(), cut / 2);
        assert_eq!(palette.colors().unwrap().len(), cut / 2);
        for i in 0..palette.len() {
            assert_eq!(palette.get(i).unwrap().to_rgb8(), RGB[i * 3..][..3]);
        }
        // One past the end, a trailing odd byte included, and the largest indices.
        for i in [palette.len(), palette.len() + 1, usize::MAX / 2, usize::MAX] {
            assert!(palette.get(i).is_err(), "cut {cut}, index {i}");
        }
    }
}
