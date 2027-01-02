//! Files made by hand, for what the fixtures cannot hold.
#![allow(dead_code)]

pub const PARAM_ROOT: u32 = 0xA4F6_CB6C;

fn word(out: &mut Vec<u8>, n: u32) {
    out.extend(n.to_le_bytes());
}

fn header(len: usize, version: u32, flags: u32) -> Vec<u8> {
    let mut out = b"AAMP".to_vec();
    for n in [version, flags, len as u32, 0, 4, 1, 1, 0, 0, 0, 0] {
        word(&mut out, n);
    }
    out.extend(b"xml\0");
    out
}

/// A file with a root list that has one object of these parameters. Each is a type, the blob of data it
/// points into, and how many bytes into the blob (4 for a buffer, which has its count first).
/// `blobs` follow the parameters.
pub fn with_params(params: &[(u8, usize, usize)], blobs: &[Vec<u8>]) -> Vec<u8> {
    let mut out = header(0, 2, 3);
    // The root list at 0x34, its object at 0x40, the parameters at 0x48.
    for n in [PARAM_ROOT, 3, 3 | 1 << 16] {
        word(&mut out, n);
    }
    word(&mut out, 0x1234);
    word(&mut out, 2 | (params.len() as u32) << 16);
    let params_at = out.len();
    let data_at = params_at + params.len() * 8;
    let mut starts = Vec::new();
    let mut at = data_at;
    for blob in blobs {
        starts.push(at);
        at += blob.len().next_multiple_of(4);
    }
    for (k, &(kind, blob, skip)) in params.iter().enumerate() {
        let here = params_at + k * 8;
        word(&mut out, k as u32 + 1);
        word(
            &mut out,
            ((starts[blob] + skip - here) / 4) as u32 | u32::from(kind) << 24,
        );
    }
    for blob in blobs {
        out.extend(blob);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    let len = out.len() as u32;
    out[12..16].copy_from_slice(&len.to_le_bytes());
    out
}

/// A file whose root list leads to a block of `blocks[0]` lists, each of which leads to the next block,
/// and so on. Each list of block `i` points at block `i + 1`, and the last block has no lists.
pub fn nested(counts: &[u16]) -> Vec<u8> {
    let mut out = header(0, 2, 3);
    let mut at = out.len();
    let mut blocks = Vec::new();
    // The root is a block of one list with `counts[0]`.
    let mut all = vec![1u16];
    all.extend(counts);
    all.push(0);
    for &n in &all {
        blocks.push(at);
        at += n as usize * 12;
    }
    for (i, &n) in all.iter().enumerate() {
        for k in 0..n as usize {
            let here = blocks[i] + k * 12;
            let next = blocks.get(i + 1).copied().unwrap_or(here);
            let count = all.get(i + 1).copied().unwrap_or(0);
            word(&mut out, if i == 0 { PARAM_ROOT } else { 7 });
            word(
                &mut out,
                (((next - here) / 4) as u32).min(0xFFFF) | u32::from(count) << 16,
            );
            word(&mut out, (((next - here) / 4) as u32).min(0xFFFF));
        }
    }
    let len = out.len() as u32;
    out[12..16].copy_from_slice(&len.to_le_bytes());
    out
}

/// A file whose root list has itself as its only list.
pub fn cycle() -> Vec<u8> {
    let mut out = header(0, 2, 3);
    for n in [PARAM_ROOT, 1 << 16, 0] {
        word(&mut out, n);
    }
    let len = out.len() as u32;
    out[12..16].copy_from_slice(&len.to_le_bytes());
    out
}
