//! `test.smdh` is synthetic, written by `tools/make_fixtures.py`. pyctr 0.7.6 read it back there
//! and wrote the titles, region lockout and flags to `test.smdh.fields`, and the icons to
//! `*.rgb`.

use cartnip_core::{Confidence, Probe};
use cartnip_smdh::{Language, Smdh, SmdhExt};

const SMDH: &[u8] = include_bytes!("../../../../testdata/test.smdh");
const FIELDS: &str = include_str!("../../../../testdata/test.smdh.fields");
const SMALL: &[u8] = include_bytes!("../../../../testdata/test.smdh.small.rgb");
const LARGE: &[u8] = include_bytes!("../../../../testdata/test.smdh.large.rgb");

const LANGUAGES: [Language; 12] = [
    Language::Japanese,
    Language::English,
    Language::French,
    Language::German,
    Language::Italian,
    Language::Spanish,
    Language::SimplifiedChinese,
    Language::Korean,
    Language::Dutch,
    Language::Portuguese,
    Language::Russian,
    Language::TraditionalChinese,
];

#[test]
fn titles_and_settings_like_pyctr() {
    let smdh = SMDH.as_smdh().unwrap();
    let mut lines = FIELDS.lines();
    for language in LANGUAGES {
        let title = smdh.title(language).unwrap();
        let expected: Vec<String> = lines
            .next()
            .unwrap()
            .split('\t')
            .skip(1)
            .map(|field| field.replace("\\n", "\n"))
            .collect();
        assert_eq!(expected, [title.short, title.long, title.publisher]);
    }
    let lockout = format!("region_lockout\t{}", smdh.region_lockout());
    assert_eq!(lines.next(), Some(lockout.as_str()));
    let flags = format!("flags\t{}", smdh.flags());
    assert_eq!(lines.next(), Some(flags.as_str()));
}

#[test]
fn the_rest_as_written() {
    let smdh = SMDH.as_smdh().unwrap();
    assert_eq!(smdh.version(), 1);
    assert_eq!(smdh.age_ratings()[..3], [0x80, 0x81, 0x82]);
    assert_eq!(smdh.eula_version(), (1, 2));
    assert_eq!(smdh.streetpass_id(), 0xCAFE_1234);
}

#[test]
fn icons_like_pyctr() {
    let smdh = SMDH.as_smdh().unwrap();
    for (icon, expected) in [
        (smdh.small_icon().unwrap(), SMALL),
        (smdh.large_icon().unwrap(), LARGE),
    ] {
        assert_eq!(icon.len() * 3, expected.len());
        // pyctr rounds down where the crate repeats bits, so compare the 5 or 6 stored bits.
        for (pixel, other) in icon.iter().zip(expected.chunks(3)) {
            assert_eq!(pixel[0] >> 3, other[0] >> 3);
            assert_eq!(pixel[1] >> 2, other[1] >> 2);
            assert_eq!(pixel[2] >> 3, other[2] >> 3);
        }
    }
}

#[test]
fn full_intensity_is_255() {
    let mut file = SMDH.to_vec();
    file[0x2040..0x2042].copy_from_slice(&[0xFF, 0xFF]);
    let icon = file.as_slice().as_smdh().unwrap().small_icon().unwrap();
    assert_eq!(icon[0], [255, 255, 255]);
}

#[test]
fn unpaired_surrogates_are_replaced() {
    let mut file = SMDH.to_vec();
    file[8..12].copy_from_slice(&[0x00, 0xD8, 0, 0]);
    let smdh = file.as_slice().as_smdh().unwrap();
    assert_eq!(smdh.title(Language::Japanese).unwrap().short, "\u{FFFD}");
}

#[test]
fn probes() {
    assert_eq!(Smdh::probe(&SMDH), Confidence::Certain);
    assert_eq!(Smdh::probe(&&SMDH[..0x36BF]), Confidence::Likely); // magic, but cut
    assert_eq!(Smdh::probe(&&b"SARC"[..]), Confidence::No);
}

fn use_it(data: &[u8]) {
    let _ = Smdh::probe(&data);
    let Ok(smdh) = data.as_smdh() else { return };
    for language in LANGUAGES {
        let _ = smdh.title(language);
    }
    let _ = (smdh.version(), smdh.age_ratings(), smdh.eula_version());
    let _ = (smdh.region_lockout(), smdh.flags(), smdh.streetpass_id());
    assert_eq!(smdh.small_icon().unwrap().len(), 576);
    assert_eq!(smdh.large_icon().unwrap().len(), 2304);
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    let mut damaged = SMDH.to_vec();
    // Reading everything takes a while, so the titles and icons are sampled.
    for i in (0..SMDH.len()).filter(|&i| i < 0x40 || (0x2000..0x2040).contains(&i) || i % 13 == 0) {
        for value in [0x00, 0xFF, SMDH[i] ^ 0x55] {
            damaged[i] = value;
            use_it(&damaged);
        }
        damaged[i] = SMDH[i];
    }
    // Every length short of the whole file is refused.
    for len in 0..SMDH.len() {
        assert!(SMDH[..len].as_smdh().is_err());
    }
    use_it(SMDH);
}
