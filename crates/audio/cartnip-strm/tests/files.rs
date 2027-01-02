//! The `.strm` files were written by ndspy 4.2.0 (random samples, random ADPCM blocks), the `.pcm`
//! beside them is what vgmstream r2168 decodes from them, and `strm.fields` is what ndspy reads
//! back from the headers. See `tools/make_fixtures.py`. No real game stream was available.

use cartnip_core::{Confidence, Probe};
use cartnip_strm::{Encoding, Strm, StrmExt};

const NAMES: [&str; 4] = ["pcm8", "pcm16", "adpcm", "adpcm1"];
const PCM8: &[u8] = include_bytes!("../../../../testdata/pcm8.strm");
const PCM16: &[u8] = include_bytes!("../../../../testdata/pcm16.strm");
const ADPCM: &[u8] = include_bytes!("../../../../testdata/adpcm.strm");
const ADPCM1: &[u8] = include_bytes!("../../../../testdata/adpcm1.strm");
const PCM: [&[u8]; 4] = [
    include_bytes!("../../../../testdata/pcm8.strm.pcm"),
    include_bytes!("../../../../testdata/pcm16.strm.pcm"),
    include_bytes!("../../../../testdata/adpcm.strm.pcm"),
    include_bytes!("../../../../testdata/adpcm1.strm.pcm"),
];
const FIELDS: &str = include_str!("../../../../testdata/strm.fields");

fn file(name: &str) -> &'static [u8] {
    match name {
        "pcm8" => PCM8,
        "pcm16" => PCM16,
        "adpcm" => ADPCM,
        _ => ADPCM1,
    }
}

#[test]
fn headers_match_what_ndspy_reads() {
    for (name, line) in NAMES.iter().zip(FIELDS.lines()) {
        let f: Vec<&str> = line.split(' ').collect();
        assert_eq!(f[0], *name);
        let strm = file(name).as_strm().unwrap();
        let encoding =
            [Encoding::Pcm8, Encoding::Pcm16, Encoding::Adpcm][f[1].parse::<usize>().unwrap()];
        assert_eq!(strm.encoding(), encoding, "{name}");
        assert_eq!(strm.loop_start().is_some(), f[2] == "1", "{name}");
        assert_eq!(strm.channels().to_string(), f[3], "{name}");
        assert_eq!(strm.sample_rate().to_string(), f[4], "{name}");
        if strm.loop_start().is_some() {
            assert_eq!(strm.loop_start().unwrap().to_string(), f[5], "{name}");
        }
        assert_eq!(strm.sample_count().to_string(), f[6], "{name}");
        assert_eq!(strm.block_count().to_string(), f[7], "{name}");
    }
}

#[test]
fn samples_match_what_vgmstream_decodes() {
    for (name, expected) in NAMES.iter().zip(PCM) {
        let strm = file(name).as_strm().unwrap();
        let channels: Vec<Vec<i16>> = (0..strm.channels())
            .map(|c| strm.decode(c).unwrap())
            .collect();
        let mut interleaved = Vec::new();
        for i in 0..channels[0].len() {
            for channel in &channels {
                interleaved.extend(channel[i].to_le_bytes());
            }
        }
        assert_eq!(
            interleaved.len(),
            strm.sample_count() as usize * strm.channels() * 2,
            "{name}"
        );
        assert!(interleaved == expected, "{name}");
    }
}

#[test]
fn blocks_and_channels_are_checked() {
    let strm = ADPCM.as_strm().unwrap();
    assert_eq!((strm.block_count(), strm.channels()), (3, 2));
    // Two blocks of 36 bytes, then one of 20, in each channel.
    let sizes: Vec<u64> = (0..3)
        .map(|i| cartnip_core::Source::size(&strm.block(1, i).unwrap()))
        .collect();
    assert_eq!(sizes, [36, 36, 20]);
    assert!(strm.block(2, 0).is_err());
    assert!(strm.block(0, 3).is_err());
    assert!(strm.block(usize::MAX, usize::MAX).is_err());
    assert!(strm.decode(2).is_err());
    // One ADPCM block does not count its header in the size, which ndspy knows too.
    assert_eq!(
        cartnip_core::Source::size(&ADPCM1.as_strm().unwrap().block(0, 0).unwrap()),
        204
    );
}

#[test]
fn probe_knows_the_stream() {
    assert_eq!(Strm::probe(&ADPCM), Confidence::Certain);
    assert_eq!(Strm::probe(&&ADPCM[4..]), Confidence::No);
}

#[test]
fn impossible_headers_are_rejected() {
    let set = |at: usize, value: &[u8]| {
        let mut data = PCM16.to_vec();
        data[at..at + value.len()].copy_from_slice(value);
        data
    };
    // Unknown encodings, no channels, three channels.
    assert!(set(0x18, &[3]).as_strm().is_err());
    assert!(set(0x1A, &[0]).as_strm().is_err());
    assert!(set(0x1A, &[3]).as_strm().is_err());
    // More blocks or bigger blocks than the file holds, and empty blocks that would go on for ever.
    assert!(set(0x2C, &u32::MAX.to_le_bytes()).as_strm().is_err());
    assert!(set(0x30, &u32::MAX.to_le_bytes()).as_strm().is_err());
    assert!(set(0x38, &u32::MAX.to_le_bytes()).as_strm().is_err());
    assert!(set(0x30, &0u32.to_le_bytes()).as_strm().is_err());
    // Several fields at extremes at once: their product does not fit in 64 bits.
    let mut data = PCM16.to_vec();
    for at in [0x2C, 0x30, 0x38] {
        data[at..at + 4].fill(0xFF);
    }
    assert!(data.as_strm().is_err());
    for channels in [1, 2] {
        for (blocks, block, last) in [
            (u32::MAX, u32::MAX, u32::MAX),
            (u32::MAX, 2, u32::MAX),
            (2, u32::MAX, u32::MAX),
        ] {
            let mut data = PCM16.to_vec();
            data[0x1A] = channels;
            for (at, v) in [(0x2C, blocks), (0x30, block), (0x38, last)] {
                data[at..at + 4].copy_from_slice(&v.to_le_bytes());
            }
            assert!(data.as_strm().is_err());
        }
    }
    // A data block that is not where the header block says.
    assert!(set(0x14, &0x40u32.to_le_bytes()).as_strm().is_err());
    assert!(set(0x14, &u32::MAX.to_le_bytes()).as_strm().is_err());
    // No blocks is an empty stream.
    let data = set(0x2C, &0u32.to_le_bytes());
    let empty = data.as_strm().unwrap();
    assert!(empty.decode(0).unwrap().is_empty());
    // The header may promise fewer samples than the blocks hold, never more than they do.
    let data = set(0x24, &5u32.to_le_bytes());
    let short = data.as_strm().unwrap();
    assert_eq!(short.decode(0).unwrap().len(), 5);
    let data = set(0x24, &u32::MAX.to_le_bytes());
    let long = data.as_strm().unwrap();
    assert_eq!(long.decode(0).unwrap().len(), 32 + 32 + 12);
}

/// Every way in that does not panic or allocate much.
fn walk(data: &[u8]) {
    let Ok(strm) = data.as_strm() else { return };
    assert!(strm.channels() <= 2);
    for channel in 0..strm.channels() {
        if let Ok(samples) = strm.decode(channel) {
            // At most two samples for each byte (ADPCM), and none past the count in the header.
            assert!(samples.len() <= data.len() * 2);
            assert!(samples.len() <= strm.sample_count() as usize);
        }
    }
}

#[test]
fn damaged_and_cut_streams_never_panic() {
    for name in NAMES {
        let data = file(name);
        // The blocks are read whole: cutting into them is an error.
        let strm = data.as_strm().unwrap();
        let end = data.len();
        let last = cartnip_core::Source::size(
            &strm
                .block(strm.channels() - 1, strm.block_count() - 1)
                .unwrap(),
        );
        for cut in 0..end - last as usize {
            assert!(data[..cut].as_strm().is_err(), "{name} cut at {cut}");
        }
        for cut in end - last as usize..end {
            walk(&data[..cut]);
        }
        let mut data = data.to_vec();
        for at in 0..data.len() {
            for value in [0, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
                let original = std::mem::replace(&mut data[at], value);
                walk(&data);
                data[at] = original;
            }
        }
    }
}
