//! The expected lines come from pyctr and ctrtool, see `tools/fixtures/ticket.py`.

use cartnip_core::{Error, Result};
use cartnip_ticket::{SignatureType, Ticket, TicketExt};
use std::fmt::Write;

macro_rules! file {
    ($name:literal) => {
        include_bytes!(concat!("../../../../testdata/", $name))
    };
}
macro_rules! text {
    ($name:literal) => {
        include_str!(concat!("../../../../testdata/", $name))
    };
}

/// A file, what pyctr took from it (RSA-2048 only), and what ctrtool read (RSA-2048 with SHA-256 and a content
/// index only).
const FILES: [(&[u8], Option<&str>, Option<&str>); 8] = [
    (file!("sig10000.tik"), None, None),
    (
        file!("sig10001.tik"),
        Some(text!("sig10001.tik.pyctr")),
        None,
    ),
    (file!("sig10002.tik"), None, None),
    (file!("sig10003.tik"), None, None),
    (
        file!("sig10004.tik"),
        Some(text!("sig10004.tik.pyctr")),
        Some(text!("sig10004.tik.ctrtool")),
    ),
    (file!("sig10005.tik"), None, None),
    (
        file!("many.tik"),
        Some(text!("many.tik.pyctr")),
        Some(text!("many.tik.ctrtool")),
    ),
    (file!("old.tik"), None, None),
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The three fields that pyctr takes.
fn pyctr(data: &[u8]) -> Result<String> {
    let t = data.as_ticket()?;
    Ok(format!(
        "titlekey {}\ncommon_key_index {}\ntitle_id {:016x}\n",
        hex(&t.title_key()),
        t.common_key_index(),
        t.title_id()
    ))
}

/// The lines that ctrtool's text gives, from this crate's.
fn ctrtool(data: &[u8]) -> Result<String> {
    let t = data.as_ticket()?;
    let v = t.title_version();
    let mut o = String::new();
    let _ = writeln!(
        o,
        "sigtype RSA-2048-SHA256 (0x{:x})\nissuer {}\ntitlekey {}\nticketid {:016x}\ndeviceid {:08x}\ntitleid {:016x}\nticketversion {}.{}.{}\nlicensetype {:02x}\nkeyid {:02x}\necaccountid {:08x}",
        t.signature_type().code(),
        String::from_utf8_lossy(t.issuer().as_bytes()),
        hex(&t.title_key()).to_uppercase(),
        t.ticket_id(),
        t.console_id(),
        t.title_id(),
        v >> 10,
        (v >> 4) & 0x3F,
        v & 0xF,
        t.license_type(),
        t.common_key_index(),
        t.eshop_account_id(),
    );
    if let Some(count) = t.launch_count() {
        let _ = writeln!(o, "demolaunchcnt {count}");
    }
    let index = t.content_index()?.expect("a content index");
    for content in 0..=u16::MAX {
        if index.enabled(content)? {
            let _ = writeln!(o, "enabled 0x{content:04x}");
        }
    }
    Ok(o)
}

#[test]
fn everything_matches_pyctr_and_ctrtool() {
    for (data, py, ctr) in FILES {
        if let Some(py) = py {
            assert_eq!(pyctr(data).unwrap(), py);
        }
        if let Some(ctr) = ctr {
            assert_eq!(ctrtool(data).unwrap(), ctr);
        }
    }
}

#[test]
fn the_fields_that_no_other_reader_prints() {
    let t = file!("many.tik").as_ticket().unwrap();
    assert_eq!(t.signature_type(), SignatureType::Rsa2048Sha256);
    assert_eq!(t.signature().unwrap().len(), 0x100);
    assert_eq!(t.signature().unwrap()[2], 11);
    assert_eq!(t.ecc_public_key()[0], 0x40);
    assert_eq!(t.ecc_public_key()[0x3B], 0x7B);
    assert_eq!(
        (t.version(), t.ca_crl_version(), t.signer_crl_version()),
        (1, 2, 3)
    );
    assert_eq!(t.audit(), 7);
    assert_eq!(t.limit(0), Ok((4, 3)));
    assert_eq!(t.limit(1), Ok((1, 100)));
    assert_eq!(t.limit(2), Ok((4, 5)));
    assert_eq!(t.limit(3), Ok((0, 0)));
    assert_eq!(t.limit(8), Err(Error::Invalid("no such limit")));
    // The last limit of that code counts.
    assert_eq!(t.launch_count(), Some(5));
    let index = t.content_index().unwrap().unwrap();
    assert_eq!(index.len(), 2);
    assert!(!index.is_empty());
    let section = index.section(1).unwrap();
    assert_eq!(
        (section.kind, section.record_size, section.records),
        (1, 0x20, 1)
    );
    assert_eq!(index.section(2), Err(Error::Invalid("no such section")));
    // Only the records of the section of contents count, and not one above 0xFC00.
    assert!(index.enabled(0).unwrap() && index.enabled(12).unwrap());
    assert!(!index.enabled(1).unwrap() && !index.enabled(0xFC01).unwrap());
    assert!(index.enabled(0xFC07).unwrap() && !index.enabled(0xFC06).unwrap());
    let plain = file!("sig10004.tik").as_ticket().unwrap();
    assert_eq!(plain.launch_count(), Some(3));
    // A ticket can end after its header.
    let old = file!("old.tik").as_ticket().unwrap();
    assert!(old.content_index().unwrap().is_none());
    assert_eq!(old.title_id(), 0x0004_0000_0005_5D00);
}

fn walk(data: &[u8]) {
    let Ok(t) = data.as_ticket() else { return };
    let _ = (t.issuer(), t.title_key(), t.title_id(), t.launch_count());
    let _ = t.signature().map(|s| s.len());
    for i in 0..8 {
        let _ = t.limit(i);
    }
    if let Ok(Some(index)) = t.content_index() {
        for s in 0..index.len().min(64) {
            let _ = index.section(s);
        }
        for content in [0, 1, 0x3FF, 0x400, 0xFC00, 0xFFFF] {
            let _ = index.enabled(content);
        }
    }
}

#[test]
fn damaged_and_cut_files_never_panic() {
    for (file, _, _) in FILES {
        // Only a cut into the header is an error: the content index is optional and cut by its size field.
        let (size, padding) = file.as_ticket().unwrap().signature_type().sizes();
        let header_end = (4 + size + padding + 0x164) as usize;
        for end in 0..header_end {
            assert!(file[..end].as_ticket().is_err(), "cut at {end}");
        }
        for end in header_end..file.len() {
            walk(&file[..end]);
        }
        let mut data = file.to_vec();
        for at in 0..data.len() {
            for value in [0, 1, 0x7F, 0xFF, data[at] ^ 0x80, data[at] ^ 1] {
                let original = std::mem::replace(&mut data[at], value);
                walk(&data);
                data[at] = original;
            }
        }
        for at in (0..data.len() - 3).step_by(4) {
            for value in [0x7FFF_FFFF_u32, u32::MAX, 0x0001_0000] {
                let original: [u8; 4] = data[at..at + 4].try_into().unwrap();
                data[at..at + 4].copy_from_slice(&value.to_be_bytes());
                walk(&data);
                data[at..at + 4].copy_from_slice(&original);
            }
        }
    }
}

#[test]
fn what_is_invalid() {
    let mut data = file!("sig10004.tik").to_vec();
    data[1] = 2;
    assert_eq!(
        data.as_ticket().err(),
        Some(Error::Invalid("signature type"))
    );
    // The content index, at 0x2A4: its version, header size, section table offset and entry size.
    for (at, value, what) in [
        (0x2A5, 2, "content index header"),
        (0x2A7, 0x10, "content index header"),
        (0x2AF, 0x10, "content index section headers"),
        (0x2B3, 0x10, "content index section headers"),
    ] {
        let mut data = file!("sig10004.tik").to_vec();
        data[at] = value;
        assert_eq!(
            data.as_ticket().unwrap().content_index().err(),
            Some(Error::Invalid(what)),
            "{at:#x}"
        );
    }
    // Sizes that leave the file, the records that leave the index and records of another size.
    let mut data = file!("sig10004.tik").to_vec();
    data[0x2A8..0x2AC].copy_from_slice(&0x1000_u32.to_be_bytes());
    assert!(matches!(
        data.as_ticket().unwrap().content_index(),
        Err(Error::OutOfBounds { .. })
    ));
    let mut data = file!("sig10004.tik").to_vec();
    data[0x2B8 + 7] = 0xFF;
    assert!(matches!(
        data.as_ticket().unwrap().content_index(),
        Err(Error::OutOfBounds { .. })
    ));
    let mut data = file!("sig10004.tik").to_vec();
    data[0x2B8 + 11] = 0x20;
    assert_eq!(
        data.as_ticket().unwrap().content_index().err(),
        Some(Error::Invalid("size of content records"))
    );
    // A header with three bytes after it is not a content index.
    let mut data = file!("old.tik").to_vec();
    data.extend_from_slice(&[1, 2, 3]);
    assert!(matches!(
        data.as_ticket().unwrap().content_index(),
        Err(Error::OutOfBounds { .. })
    ));
}

#[test]
fn the_probe_follows_the_rule() {
    use cartnip_core::{Confidence, Probe};
    assert_eq!(
        Ticket::probe(&file!("sig10003.tik").as_slice()),
        Confidence::Likely
    );
    assert_eq!(
        Ticket::probe(&file!("old.tik").as_slice()),
        Confidence::Likely
    );
    assert_eq!(
        Ticket::probe(&&file!("sig10003.tik")[..300]),
        Confidence::No
    );
    assert_eq!(Ticket::probe(&&[0_u8; 0x2000][..]), Confidence::No);
}
