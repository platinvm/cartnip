//! Files made by hand, for what the fixtures cannot hold.
#![allow(dead_code)]

fn word(big: bool, n: u32) -> [u8; 4] {
    if big {
        n.to_be_bytes()
    } else {
        n.to_le_bytes()
    }
}

/// A file of this encoding (0 to 2) and version, with these sections, each padded to 16 bytes.
pub fn file(big: bool, encoding: u8, version: u8, sections: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut out = b"MsgStdBn".to_vec();
    out.extend(if big { [0xFE, 0xFF] } else { [0xFF, 0xFE] });
    out.extend([0, 0, encoding, version]);
    out.extend(if big {
        (sections.len() as u16).to_be_bytes()
    } else {
        (sections.len() as u16).to_le_bytes()
    });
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

/// A TXT2 body: the given texts (already encoded, with their zero), at consecutive offsets.
pub fn txt2(big: bool, texts: &[Vec<u8>]) -> Vec<u8> {
    let mut out = word(big, texts.len() as u32).to_vec();
    let mut at = 4 + texts.len() as u32 * 4;
    for text in texts {
        out.extend(word(big, at));
        at += text.len() as u32;
    }
    for text in texts {
        out.extend(text);
    }
    out
}

/// A TXT2 body with these offsets, and then the bytes.
pub fn txt2_raw(big: bool, offsets: &[u32], bytes: &[u8]) -> Vec<u8> {
    let mut out = word(big, offsets.len() as u32).to_vec();
    for &o in offsets {
        out.extend(word(big, o));
    }
    out.extend(bytes);
    out
}

pub fn utf16(big: bool, units: &[u16]) -> Vec<u8> {
    units
        .iter()
        .flat_map(|u| {
            if big {
                u.to_be_bytes()
            } else {
                u.to_le_bytes()
            }
        })
        .collect()
}

/// An LBL1 body from the slots: `(count, offset)` each, and then the bytes.
pub fn lbl1(big: bool, slots: &[(u32, u32)], bytes: &[u8]) -> Vec<u8> {
    let mut out = word(big, slots.len() as u32).to_vec();
    for &(count, offset) in slots {
        out.extend(word(big, count));
        out.extend(word(big, offset));
    }
    out.extend(bytes);
    out
}
