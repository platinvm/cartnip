//! `yay0.pack` holds six inputs and the Yay0 blocks that encoders wrote from them: the six Yay0
//! encoders of the szs crate 0.3.7 and gclib's (commit dff7278), see `tools/make_fixtures.py`. The
//! szs reader and gclib's read every block back to its input before the file was kept. The
//! encoders mostly agree for small inputs. What is compared is the decompressed output. Not tried
//! on real files.

use cartnip_core::Error;
use cartnip_yay0::{decompress, decompress_into, measure, Info, LIMIT};

const PACK: &[u8] = include_bytes!("../../../../testdata/yay0.pack");
const FIELDS: &str = include_str!("../../../../testdata/yay0.fields");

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
    assert_eq!((plain.len(), blocks.len()), (6, 32));
    for (name, block, input) in &blocks {
        assert_eq!(decompress(block).unwrap(), *input, "{name}");
        let info = measure(block).unwrap();
        assert_eq!(info.decompressed_size, input.len(), "{name}");
        // Every table ends where the file does: there is no padding.
        assert_eq!(info.compressed_size, block.len(), "{name}");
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
    assert!(words.iter().any(|b| b.0.ends_with("gclib")));
}

#[test]
fn decompress_into_replaces_and_respects_the_limit() {
    let (_, blocks) = files();
    let (name, block, input) = blocks.iter().find(|b| b.0 == "words gclib").unwrap();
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

fn block(size: u32, links: u32, bytes: u32, body: &[u8]) -> Vec<u8> {
    let mut data = b"Yay0".to_vec();
    for n in [size, links, bytes] {
        data.extend_from_slice(&n.to_be_bytes());
    }
    data.extend_from_slice(body);
    data
}

/// The size, both offsets, the flags and the longest match at the greatest distance, all at their
/// extremes at once.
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
        for body in [
            &[][..],
            &[0; 4][..],
            &[0xFF; 4][..],
            &[0, 0, 0, 0, 0x0F, 0xFF, 0xFF][..],
            &[0x80, 0, 0, 0, 0x0F, 0xFF, 0xFF, 0xFF][..],
            &[0xFF; 64][..],
            &[0x00; 64][..],
        ] {
            let len = (16 + body.len()) as u32;
            // Offsets at the start, inside the body, at its end, past it, and the greatest.
            let offsets = [
                0,
                15,
                16,
                17,
                len - 1,
                len,
                len + 1,
                0x7FFF_FFFF,
                0x8000_0000,
                u32::MAX,
            ];
            for links in offsets {
                for bytes in offsets {
                    let data = block(size, links, bytes, body);
                    let mut out = Vec::new();
                    let result = decompress_into(&data, &mut out, 1 << 20);
                    assert_eq!(result.is_ok(), measure_with_limit(&data, 1 << 20));
                    assert!(out.capacity() <= (1 << 20) + 64, "size {size:#x}");
                    if size as usize > 1 << 20
                        && (16..=len).contains(&links)
                        && (16..=len).contains(&bytes)
                    {
                        assert!(matches!(result, Err(Error::Unsupported(_))));
                        assert!(out.is_empty());
                    }
                    if !(16..=len).contains(&links) || !(16..=len).contains(&bytes) {
                        assert!(result.is_err(), "offsets outside the data are refused");
                    }
                    if size <= 1 << 24 {
                        let _ = decompress(&data);
                        let _ = measure(&data);
                    }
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
    // One literal, then matches of 273 bytes at distance 1: 1 MiB from ~13 KiB.
    let size: usize = 1 << 20;
    let matches = (size - 1usize).div_ceil(273);
    let words = (1 + matches).div_ceil(32);
    let mut flags = vec![0u8; 4 * words];
    flags[0] = 0x80;
    let links = [0x00, 0x00].repeat(matches);
    let mut bytes = vec![b'z'];
    bytes.resize(1 + matches, 0xFF);
    let link_at = 16 + flags.len();
    let mut body = flags;
    body.extend(links.iter());
    body.extend(bytes.iter());
    let data = block(
        size as u32,
        link_at as u32,
        (link_at + links.len()) as u32,
        &body,
    );
    let out = decompress(&data).unwrap();
    assert_eq!(out.len(), size);
    assert!(out.iter().all(|&b| b == b'z'));
    let info = measure(&data).unwrap();
    assert_eq!(
        (info.compressed_size, info.decompressed_size),
        (data.len(), size)
    );
    for cut in (0..data.len()).step_by(97) {
        assert!(decompress(&data[..cut]).is_err());
    }
}
