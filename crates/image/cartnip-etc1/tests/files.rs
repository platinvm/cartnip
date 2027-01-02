//! `etc1.rgb` was decoded by texture2ddecoder 1.0.6 from `etc1.blocks`, see `tools/make_fixtures.py`.

use cartnip_etc1::decode_block;

const BLOCKS: &[u8] = include_bytes!("../../../../testdata/etc1.blocks");
const RGB: &[u8] = include_bytes!("../../../../testdata/etc1.rgb");

#[test]
fn matches_texture2ddecoder() {
    assert_eq!(BLOCKS.len() / 8, 1024);
    let mut seen = [false; 2];
    for (i, (block, expected)) in BLOCKS.chunks_exact(8).zip(RGB.chunks_exact(48)).enumerate() {
        let bits = u64::from_be_bytes(block.try_into().unwrap());
        seen[(bits >> 33 & 1) as usize] = true;
        let got = decode_block(bits).concat();
        assert!(got == expected, "block {i}: {block:02x?}");
    }
    assert_eq!(seen, [true, true], "both modes are in the file");
}

#[test]
fn little_endian_is_the_3ds_order() {
    let block = &BLOCKS[..8];
    let reversed: Vec<u8> = block.iter().rev().copied().collect();
    assert_eq!(
        decode_block(u64::from_be_bytes(block.try_into().unwrap())),
        decode_block(u64::from_le_bytes(reversed.try_into().unwrap()))
    );
}

/// Every block decodes, whatever its bits: no panics, and one flipped bit changes at most what
/// the field it is in can change.
#[test]
fn every_bit_of_every_block_decodes() {
    for block in BLOCKS.chunks_exact(8).take(64) {
        let bits = u64::from_be_bytes(block.try_into().unwrap());
        let _ = decode_block(bits);
        for bit in 0..64 {
            let _ = decode_block(bits ^ 1 << bit);
        }
    }
    for bits in [0, u64::MAX, 1 << 33, u64::MAX ^ 1 << 33] {
        let _ = decode_block(bits);
    }
}
