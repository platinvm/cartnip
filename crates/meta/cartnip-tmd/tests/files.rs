//! The expected lines come from pyctr and ctrtool, see `tools/fixtures/tmd.py`.

use cartnip_core::{Error, Result};
use cartnip_tmd::{SignatureType, TitleVersion, Tmd, TmdExt};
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

/// A file, what pyctr read from it, and what ctrtool read (which takes only RSA-2048 with SHA-256).
const FILES: [(&[u8], &str, Option<&str>); 9] = [
    (file!("sig10000.tmd"), text!("sig10000.tmd.fields"), None),
    (file!("sig10001.tmd"), text!("sig10001.tmd.fields"), None),
    (file!("sig10002.tmd"), text!("sig10002.tmd.fields"), None),
    (file!("sig10003.tmd"), text!("sig10003.tmd.fields"), None),
    (
        file!("sig10004.tmd"),
        text!("sig10004.tmd.fields"),
        Some(text!("sig10004.tmd.ctrtool")),
    ),
    (file!("sig10005.tmd"), text!("sig10005.tmd.fields"), None),
    (file!("empty.tmd"), text!("empty.tmd.fields"), None),
    (
        file!("many.tmd"),
        text!("many.tmd.fields"),
        Some(text!("many.tmd.ctrtool")),
    ),
    (file!("system.tmd"), text!("system.tmd.fields"), None),
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The lines of pyctr's reader, which skips the info records that are all zeros.
fn pyctr(data: &[u8]) -> Result<String> {
    let tmd = data.as_tmd()?;
    let mut o = String::new();
    let _ = writeln!(o, "title_id {:016x}", tmd.title_id());
    let _ = writeln!(o, "save_size {}", tmd.save_size());
    let _ = writeln!(o, "srl_save_size {}", tmd.srl_save_size());
    let _ = writeln!(o, "title_version {}", tmd.title_version().0);
    let _ = writeln!(o, "content_count {}", tmd.content_count());
    for i in 0..64 {
        let r = tmd.info_record(i)?;
        if !r.is_empty() {
            let _ = writeln!(
                o,
                "info {} {} {}",
                r.index_offset,
                r.command_count,
                hex(&r.hash)
            );
        }
    }
    for c in tmd.contents() {
        let c = c?;
        let _ = writeln!(
            o,
            "chunk {} {} {} {} {}",
            c.id,
            c.index,
            c.kind,
            c.size,
            hex(&c.hash)
        );
    }
    Ok(o)
}

/// The lines that ctrtool's text gives, from this crate's.
fn ctrtool(data: &[u8]) -> Result<String> {
    let tmd = data.as_tmd()?;
    let issuer = String::from_utf8_lossy(tmd.issuer().as_bytes()).into_owned();
    let v = tmd.title_version();
    let yes = |b| if b { "YES" } else { "NO" };
    let mut o = String::new();
    let _ = writeln!(
        o,
        "sigtype RSA-2048-SHA256 (0x{:x})\nissuer {issuer}\ntitleid {:016x}\ntitleversion {}.{}.{}\nsavedatasize 0x{:x}",
        tmd.signature_type().code(),
        tmd.title_id(),
        v.major(),
        v.minor(),
        v.micro(),
        tmd.save_size()
    );
    for c in tmd.contents() {
        let c = c?;
        let _ = writeln!(
            o,
            "contentid 0x{:08x}\nencrypted {}\noptional {}\nsize 0x{:x}\nhash {}",
            c.id,
            yes(c.encrypted()),
            yes(c.optional()),
            c.size,
            hex(&c.hash).to_uppercase()
        );
    }
    Ok(o)
}

#[test]
fn everything_matches_pyctr_and_ctrtool() {
    for (data, fields, ctr) in FILES {
        assert_eq!(pyctr(data).unwrap(), fields);
        if let Some(ctr) = ctr {
            assert_eq!(ctrtool(data).unwrap(), ctr);
        }
    }
}

#[test]
fn the_fields_that_no_other_reader_prints() {
    let tmd = file!("sig10004.tmd").as_tmd().unwrap();
    assert_eq!(tmd.signature_type(), SignatureType::Rsa2048Sha256);
    assert_eq!(tmd.signature().unwrap().len(), 0x100);
    assert_eq!(tmd.signature().unwrap()[1], 10);
    assert_eq!(tmd.issuer().as_bytes(), b"Root-CA00000003-CP0000000b");
    assert_eq!(
        (
            tmd.version(),
            tmd.ca_crl_version(),
            tmd.signer_crl_version()
        ),
        (1, 2, 3)
    );
    assert_eq!(tmd.system_version(), 0);
    assert_eq!(tmd.title_type(), 0x40);
    assert_eq!(tmd.group_id(), 0x1234);
    assert_eq!(tmd.srl_flag(), 1);
    assert_eq!(tmd.access_rights(), 0x11);
    assert_eq!(tmd.boot_content(), 1);
    assert_ne!(tmd.info_records_hash(), [0; 32]);
    let c = tmd.content(1).unwrap();
    assert!(c.encrypted() && c.optional() && !c.disc() && !c.cfm() && !c.shared());
    let c = tmd.content(2).unwrap();
    assert!(!c.encrypted() && c.cfm() && c.shared());
    assert!(tmd.content(1).unwrap().kind == 0x4001);
    assert_eq!(tmd.content(3), Err(Error::Invalid("no such content")));
    assert_eq!(
        tmd.info_record(64),
        Err(Error::Invalid("no such info record"))
    );
    assert!(tmd.info_record(2).unwrap().is_empty());
    let system = file!("system.tmd").as_tmd().unwrap();
    assert_eq!(system.system_version(), 0x0002_0040_0000_0000);
    assert_eq!(system.title_id(), 0x0004_0130_0000_1102);
    let v = TitleVersion(0x1C20);
    assert_eq!((v.major(), v.minor(), v.micro()), (7, 2, 0));
    assert_eq!(TitleVersion(0xFFFF).micro(), 15);
}

fn walk(data: &[u8]) {
    let Ok(tmd) = data.as_tmd() else { return };
    let _ = (tmd.issuer(), tmd.title_id(), tmd.title_version());
    let _ = tmd.signature().map(|s| s.len());
    for i in 0..64 {
        let _ = tmd.info_record(i);
    }
    for c in tmd.contents().take(100) {
        let _ = c.map(|c| (c.encrypted(), c.disc(), c.cfm(), c.optional(), c.shared()));
    }
}

#[test]
fn damaged_and_cut_files_never_panic() {
    for (file, _, _) in FILES {
        // Cutting the last records off is an error, as is cutting into the header. Only the records
        // that the count names must fit, so a cut after them cannot happen: the file ends there.
        for end in 0..file.len() {
            assert!(file[..end].as_tmd().is_err(), "cut at {end}");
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
    let mut data = file!("sig10004.tmd").to_vec();
    data[3] = 6;
    assert_eq!(data.as_tmd().err(), Some(Error::Invalid("signature type")));
    data[3] = 4;
    data[1] = 2;
    assert_eq!(data.as_tmd().err(), Some(Error::Invalid("signature type")));
    // A count that is more than the file holds.
    let mut data = file!("sig10004.tmd").to_vec();
    data[0x140 + 0x9E..0x140 + 0xA0].copy_from_slice(&4_u16.to_be_bytes());
    assert!(matches!(data.as_tmd(), Err(Error::OutOfBounds { .. })));
    // Bytes after the last record are not part of the file.
    let mut data = file!("sig10004.tmd").to_vec();
    data.extend_from_slice(&[1, 2, 3]);
    assert_eq!(data.as_tmd().unwrap().content_count(), 3);
}

#[test]
fn the_probe_follows_the_rule() {
    use cartnip_core::{Confidence, Probe};
    assert_eq!(
        Tmd::probe(&file!("sig10003.tmd").as_slice()),
        Confidence::Likely
    );
    assert_eq!(Tmd::probe(&&file!("sig10003.tmd")[..300]), Confidence::No);
    assert_eq!(Tmd::probe(&&[0_u8; 0x2000][..]), Confidence::No);
}
