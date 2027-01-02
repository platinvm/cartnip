//! `yaz0.pack` holds six inputs and the Yaz0 blocks that encoders wrote from them: six of the szs
//! crate 0.3.7, the yaz0 crate 0.3.0 (two levels), oead 1.3.0 (three levels) and gclib (commit
//! dff7278), see `tools/make_fixtures.py`. Each of the four libraries read every block back to its input before
//! the file was kept. The encoders differ, so the blocks for one input are not the same bytes; what
//! is compared is the decompressed output. Not tried on real files.

use cartnip_core::Error;
use cartnip_yaz0::{decompress, decompress_into, measure, Info, LIMIT};

const PACK: &[u8] = include_bytes!("../../../../testdata/yaz0.pack");
const FIELDS: &str = include_str!("../../../../testdata/yaz0.fields");

/// A block: what it is called, its bytes and what it decompresses to.
type Block = (String, &'static [u8], &'static [u8]);

/// Every input, and every block with its input.
fn files() -> (Vec<(&'static str, &'static [u8])>, Vec<Block>) {
    let (mut plain, mut blocks) = (Vec::new(), Vec::new());
    for line in FIELDS.lines() {
        let w: Vec<_> = line.split(' ').collect();
        let (name, encoder) = (w[1], w[2]);
        let (offset, len): (usize, usize) = (
            w[w.len() - 2].parse().unwrap(),
            w[w.len() - 1].parse().unwrap(),
        );
        let bytes = &PACK[offset..offset + len];
        match w[0] {
            "plain" => plain.push((name, bytes)),
            _ => {
                let input = plain.iter().find(|p| p.0 == name).unwrap().1;
                blocks.push((format!("{name} {encoder}"), bytes, input));
            }
        }
    }
    (plain, blocks)
}

/// Positions to damage or cut at: all of the first 40 and last 40, and a spread of the rest.
fn positions(len: usize) -> impl Iterator<Item = usize> {
    let stride = (len / 150).max(1);
    (0..len).filter(move |&i| i < 40 || i + 40 >= len || i % stride == 0)
}

#[test]
fn blocks_of_other_encoders() {
    let (plain, blocks) = files();
    assert_eq!((plain.len(), blocks.len()), (6, 57));
    for (name, block, input) in &blocks {
        assert_eq!(decompress(block).unwrap(), *input, "{name}");
        let info = measure(block).unwrap();
        assert_eq!(info.decompressed_size, input.len(), "{name}");
        // Encoders add up to eight bytes after the last one that is needed: zeros, or a flag
        // byte for a block with nothing in it.
        assert!(info.compressed_size <= block.len(), "{name}");
        assert!(block.len() - info.compressed_size <= 8, "{name}");
        // Nothing after the block matters.
        let mut long = block.to_vec();
        long.extend_from_slice(&[0xA5; 100]);
        assert_eq!(decompress(&long).unwrap(), *input, "{name}");
        assert_eq!(measure(&long).unwrap(), info);
    }
    // The encoders differ, and the crate has seen more than one kind of block.
    let words: Vec<_> = blocks
        .iter()
        .filter(|b| b.0.starts_with("words "))
        .collect();
    assert!(words.iter().any(|a| words.iter().any(|b| a.1 != b.1)));
}

#[test]
fn decompress_into_replaces_and_respects_the_limit() {
    let (_, blocks) = files();
    let (name, block, input) = blocks.iter().find(|b| b.0 == "words szs-mkw").unwrap();
    let mut out = vec![9; 7];
    let info = decompress_into(block, &mut out, input.len()).unwrap();
    assert_eq!(out, *input, "{name}");
    assert_eq!(info, measure(block).unwrap());
    // One byte less is over the limit, and leaves nothing behind.
    assert!(matches!(
        decompress_into(block, &mut out, input.len() - 1),
        Err(Error::Unsupported(_))
    ));
    assert!(out.is_empty());
    assert!(matches!(
        decompress_into(block, &mut out, 0),
        Err(Error::Unsupported(_))
    ));
    assert_eq!(LIMIT, 256 << 20);
}

#[test]
fn every_cut_of_every_block() {
    let (_, blocks) = files();
    for (name, block, input) in &blocks {
        let needed = measure(block).unwrap().compressed_size;
        for cut in positions(block.len()) {
            let result = decompress(&block[..cut]);
            if cut < needed {
                assert!(result.is_err(), "{name}: accepted a cut at {cut}");
            } else {
                assert_eq!(result.unwrap(), *input, "{name}: cut at {cut}");
            }
            assert_eq!(
                result_info(&block[..cut]),
                measure(&block[..cut]).ok(),
                "{name}"
            );
        }
    }
}

fn result_info(data: &[u8]) -> Option<Info> {
    let mut out = Vec::new();
    decompress_into(data, &mut out, LIMIT).ok()
}

#[test]
fn every_damaged_byte_of_every_block() {
    let (_, blocks) = files();
    for (index, (name, block, input)) in blocks.iter().enumerate() {
        for at in positions(block.len()) {
            // All 255 other values for the header of the first block of each input, four for the rest.
            let first = blocks.iter().position(|b| b.2 == *input).unwrap() == index;
            let values: Vec<u8> = if at < 16 && first {
                (0..=255).filter(|&v| v != block[at]).collect()
            } else {
                vec![0, 0xFF, block[at] ^ 1, block[at] ^ 0x80]
            };
            for value in values {
                let mut bad = block.to_vec();
                bad[at] = value;
                let measured = measure(&bad);
                let mut out = Vec::new();
                let done = decompress_into(&bad, &mut out, 1 << 24);
                match done {
                    Ok(info) => {
                        assert_eq!(out.len(), info.decompressed_size, "{name} {at} {value}");
                        assert!(info.compressed_size <= bad.len());
                        assert_eq!(measured, Ok(info));
                    }
                    // A size between 16 MiB and 256 MiB is over the limit given here only.
                    Err(Error::Unsupported(_)) => {
                        assert!(u32::from_be_bytes(bad[4..8].try_into().unwrap()) > 1 << 24)
                    }
                    Err(e) => assert_eq!(measured, Err(e), "{name} {at} {value}"),
                }
                // Memory follows the input, not the size in the header.
                assert!(
                    out.capacity() <= (1 << 20).max(bad.len() * 8) + out.len(),
                    "{name} {at} {value}"
                );
            }
        }
    }
}

fn block(size: u32, rest: [u8; 8], body: &[u8]) -> Vec<u8> {
    let mut data = b"Yaz0".to_vec();
    data.extend_from_slice(&size.to_be_bytes());
    data.extend_from_slice(&rest);
    data.extend_from_slice(body);
    data
}

/// The size, the bytes that are not read, the flags and the longest match at the greatest
/// distance, all at their extremes at once.
#[test]
fn extreme_fields_together() {
    for size in [
        u32::MAX,
        0x8000_0000,
        0x1000_0001,
        0x0FFF_FFFF,
        1 << 24,
        1 << 20,
        1,
        0,
    ] {
        for rest in [[0xFF; 8], [0; 8], [0x80, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]] {
            for body in [
                &[][..],
                &[0x00][..],
                &[0x00, 0xFF][..],
                &[0x00, 0xFF, 0xFF][..],
                // Longest match at the greatest distance, with nothing before it.
                &[0x00, 0x0F, 0xFF, 0xFF][..],
                // A literal and then that match: too far back.
                &[0x80, 0x41, 0x0F, 0xFF, 0xFF][..],
                &[0xFF; 64][..],
                &[0x00; 64][..],
            ] {
                let data = block(size, rest, body);
                let mut out = Vec::new();
                let result = decompress_into(&data, &mut out, 1 << 20);
                assert_eq!(result.is_ok(), measure_with_limit(&data, 1 << 20));
                assert!(out.capacity() <= (1 << 20) + 64, "size {size:#x}");
                if size as usize > 1 << 20 {
                    assert!(matches!(result, Err(Error::Unsupported(_))));
                    assert!(out.is_empty());
                }
                // And through the default limit, without reading or producing much.
                if size <= 1 << 24 {
                    let _ = decompress(&data);
                    let _ = measure(&data);
                }
            }
        }
    }
}

fn measure_with_limit(data: &[u8], limit: usize) -> bool {
    let size = u32::from_be_bytes(data[4..8].try_into().unwrap()) as usize;
    size <= limit && measure(data).is_ok()
}

#[test]
fn a_large_output_from_a_small_block() {
    // One literal, then matches of 273 bytes at distance 1, in groups of eight: 1 MiB from ~13 KiB.
    let size = 1 << 20;
    let mut body = vec![];
    let mut produced = 0;
    while produced < size {
        let mut flags = 0;
        let mut group = vec![];
        for bit in (0..8).rev() {
            if produced >= size {
                break;
            }
            if produced == 0 {
                flags |= 1 << bit;
                group.push(b'z');
                produced += 1;
            } else {
                group.extend_from_slice(&[0x00, 0x00, 0xFF]);
                produced += 273;
            }
        }
        body.push(flags);
        body.extend(group);
    }
    let data = block(size as u32, [0; 8], &body);
    let out = decompress(&data).unwrap();
    assert_eq!(out.len(), size);
    assert!(out.iter().all(|&b| b == b'z'));
    let info = measure(&data).unwrap();
    assert_eq!(
        (info.compressed_size, info.decompressed_size),
        (data.len(), size)
    );
    // A cut at any group still is an error.
    for cut in (0..data.len()).step_by(97) {
        assert!(decompress(&data[..cut]).is_err());
    }
}
