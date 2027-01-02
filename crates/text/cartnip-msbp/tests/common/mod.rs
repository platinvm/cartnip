//! Files made by hand, for what the fixtures cannot hold.
#![allow(dead_code)]

pub fn word(big: bool, n: u32) -> [u8; 4] {
    if big {
        n.to_be_bytes()
    } else {
        n.to_le_bytes()
    }
}

pub fn half(big: bool, n: u16) -> [u8; 2] {
    if big {
        n.to_be_bytes()
    } else {
        n.to_le_bytes()
    }
}

/// A file of this encoding (0 to 2) and version, with these sections, each padded to 16 bytes.
pub fn file(big: bool, encoding: u8, version: u8, sections: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut out = b"MsgPrjBn".to_vec();
    out.extend(if big { [0xFE, 0xFF] } else { [0xFF, 0xFE] });
    out.extend([0, 0, encoding, version]);
    out.extend(half(big, sections.len() as u16));
    out.extend([0, 0, 0, 0, 0, 0]);
    out.extend([0; 10]);
    for (kind, body) in sections {
        out.extend(*kind);
        out.extend(word(big, body.len() as u32));
        out.extend([0; 8]);
        out.extend(body);
        while out.len() % 16 != 0 {
            out.push(0xAB);
        }
    }
    let len = out.len() as u32;
    out[0x12..0x16].copy_from_slice(&word(big, len));
    out
}

/// The body of a section of offsets: a 16-bit count, 2 bytes of padding, these offsets, and the bytes.
pub fn offsets16(big: bool, offsets: &[u32], bytes: &[u8]) -> Vec<u8> {
    let mut out = half(big, offsets.len() as u16).to_vec();
    out.extend([0, 0]);
    for &o in offsets {
        out.extend(word(big, o));
    }
    out.extend(bytes);
    out
}

/// The body of a section of offsets with a 32-bit count.
pub fn offsets32(big: bool, offsets: &[u32], bytes: &[u8]) -> Vec<u8> {
    let mut out = word(big, offsets.len() as u32).to_vec();
    for &o in offsets {
        out.extend(word(big, o));
    }
    out.extend(bytes);
    out
}
