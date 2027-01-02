//! The raw saves and the DeSmuME files were written by `tools/fixtures/ds_save.py`, and so were the
//! no$gba files (no other writer was at hand): what DeSmuME's code makes of each is in `ds_save.index`,
//! and of each damaged copy of three small files in `ds_save_damage.*.desmume`. Not tried on real saves.

use cartnip_core::{Confidence, Error, Probe};
use cartnip_ds_save::{padded_size, trimmed_len, Format, Save, SaveExt, FOOTER_SIZE, SIZES};

const INDEX: &str = include_str!("../../../../testdata/ds_save.index");
const PADTRIM: &str = include_str!("../../../../testdata/ds_save.padtrim");

macro_rules! files {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../../../../testdata/", $name)) as &[u8])),*]
    };
}

const FILES: &[(&str, &[u8])] = files![
    "ds_save_raw_512.sav",
    "ds_save_raw_8192.sav",
    "ds_save_raw_32768.sav",
    "ds_save_raw_65536.sav",
    "ds_save_raw_1000.sav",
    "ds_save_raw_16.sav",
    "ds_save_dsv_512.dsv",
    "ds_save_dsv_8192.dsv",
    "ds_save_dsv_65536.dsv",
    "ds_save_dsv_odd.dsv",
    "ds_save_dsv_version1.dsv",
    "ds_save_dsv_only_footer.dsv",
    "ds_save_nogba_m0_8192.sav",
    "ds_save_nogba_m1_8192.sav",
    "ds_save_nogba_m1_512_blank.sav",
    "ds_save_nogba_m1_run300.sav",
    "ds_save_nogba_m1_long.sav",
    "ds_save_nogba_m1_wasteful_literal.sav",
    "ds_save_nogba_m1_wasteful_run.sav",
    "ds_save_nogba_m0_512.sav",
];

fn file(name: &str) -> &'static [u8] {
    FILES.iter().find(|f| f.0 == name).unwrap().1
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                0xEDB8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// What this crate says about `bytes`, in the words of the DeSmuME program.
fn ours(bytes: &[u8]) -> String {
    let Ok(save) = bytes.as_save() else {
        return "err".into();
    };
    let Ok(data) = save.data() else {
        return "err".into();
    };
    match (save.format(), save.footer()) {
        (Format::Dsv, Some(f)) => format!(
            "dsv {} {} {} {} {} {}",
            f.written,
            f.padded,
            f.memory,
            f.address_size,
            f.size,
            data.len()
        ),
        (Format::NoGba, _) => format!("nogba {} {:08x}", data.len(), crc32(&data)),
        _ => format!("raw {}", data.len()),
    }
}

/// Whether DeSmuME and this crate may differ here: a no$gba signature that is then contradicted is raw
/// to DeSmuME and an error here; an empty file is refused; so is a footer of a version that does not exist.
fn may_differ(bytes: &[u8], said: &str) -> bool {
    let signature = bytes.starts_with(b"NocashGbaBackupMediaSavDataFile")
        && bytes.len() >= 0x4C
        && bytes[0x1F] == 0x1A
        && &bytes[0x40..0x44] == b"SRAM";
    (said.starts_with("raw") && signature)
        || (said == "raw 0" && bytes.is_empty())
        || said == "dsv-bad-version"
}

#[test]
fn files_like_desmume() {
    assert_eq!(INDEX.lines().count(), FILES.len());
    for ((name, bytes), line) in FILES.iter().zip(INDEX.lines()) {
        let (written, said) = line.split_once(' ').unwrap();
        assert_eq!(written, *name);
        if said == "dsv-bad-version" {
            assert!(
                matches!(bytes.as_save(), Err(Error::Unsupported(_))),
                "{name}"
            );
        } else {
            assert_eq!(ours(bytes), said, "{name}");
        }
    }
}

#[test]
fn kinds_and_probe() {
    let dsv = file("ds_save_dsv_8192.dsv").as_save().unwrap();
    assert_eq!(dsv.format(), Format::Dsv);
    assert_eq!(dsv.footer().unwrap().written, 3000);
    assert_eq!(dsv.len(), 8192);
    assert!(dsv.is_standard_size());
    assert_eq!(dsv.data().unwrap(), &file("ds_save_dsv_8192.dsv")[..8192]);
    assert_eq!(
        Save::probe(&file("ds_save_dsv_8192.dsv")),
        Confidence::Certain
    );
    // The two methods give the same data, and the stored one is just what follows the header.
    let m1 = file("ds_save_nogba_m1_8192.sav").as_save().unwrap();
    assert_eq!(m1.format(), Format::NoGba);
    assert_eq!(
        m1.data().unwrap(),
        &file("ds_save_nogba_m0_8192.sav")[0x4C..]
    );
    assert_eq!(
        Save::probe(&file("ds_save_nogba_m1_8192.sav")),
        Confidence::Certain
    );
    assert_eq!(
        Save::probe(&file("ds_save_raw_8192.sav")),
        Confidence::Likely
    );
    assert_eq!(Save::probe(&file("ds_save_raw_1000.sav")), Confidence::No);
    let raw = file("ds_save_raw_1000.sav").as_save().unwrap();
    assert!(!raw.is_standard_size());
    assert_eq!(padded_size(raw.data().unwrap().len()), Some(8192));
    assert!(b"".as_save().is_err());
    assert_eq!(FOOTER_SIZE, 122);
}

#[test]
fn damaged_files_like_desmume() {
    let mut differences = Vec::new();
    for (name, small, said) in [
        (
            "dsv",
            &include_bytes!("../../../../testdata/ds_save_damage.dsv")[..],
            include_str!("../../../../testdata/ds_save_damage.dsv.desmume"),
        ),
        (
            "nogba_m0",
            &include_bytes!("../../../../testdata/ds_save_damage.nogba_m0")[..],
            include_str!("../../../../testdata/ds_save_damage.nogba_m0.desmume"),
        ),
        (
            "nogba_m1",
            &include_bytes!("../../../../testdata/ds_save_damage.nogba_m1")[..],
            include_str!("../../../../testdata/ds_save_damage.nogba_m1.desmume"),
        ),
    ] {
        let mut variants = Vec::new();
        for i in 0..small.len() {
            let mut values = vec![0, 1, 0x7F, 0x80, 0xFF, small[i] ^ 0x55];
            values.sort_unstable();
            values.dedup();
            for v in values.into_iter().filter(|&v| v != small[i]) {
                let mut q = small.to_vec();
                q[i] = v;
                variants.push(q);
            }
        }
        variants.extend((0..small.len()).map(|n| small[..n].to_vec()));
        assert_eq!(variants.len(), said.lines().count(), "{name}");
        for (q, line) in variants.iter().zip(said.lines()) {
            let ours = ours(q);
            if ours != line && !may_differ(q, line) {
                differences.push(format!("{name}: {line} / {ours}"));
            }
        }
    }
    assert!(
        differences.is_empty(),
        "{} differences: {:?}",
        differences.len(),
        &differences[..differences.len().min(8)]
    );
}

#[test]
fn sizes_pad_and_trim_like_desmume() {
    for line in PADTRIM.lines() {
        let w: Vec<_> = line.split(' ').collect();
        if w[0] == "pad" {
            let (n, said): (usize, usize) = (w[1].parse().unwrap(), w[2].parse().unwrap());
            // Above 64 MiB DeSmuME gives the size back.
            assert_eq!(padded_size(n).unwrap_or(n), said, "pad {n}");
        } else {
            let data: Vec<u8> = (0..w[1].len() / 2)
                .map(|i| u8::from_str_radix(&w[1][2 * i..2 * i + 2], 16).unwrap())
                .collect();
            assert_eq!(
                trimmed_len(&data),
                w[2].parse::<usize>().unwrap(),
                "trim {}",
                w[1]
            );
        }
    }
    assert!(PADTRIM.lines().count() > 100);
    assert_eq!(SIZES.len(), 13);
    assert!(SIZES.windows(2).all(|p| p[0] < p[1]));
}

/// Headers that promise far more than the file has.
#[test]
fn lying_headers_cost_little() {
    let mut f = file("ds_save_nogba_m1_run300.sav").to_vec();
    f.truncate(0x50 + 8);
    f[0x4C..0x50].copy_from_slice(&0x0400_0000u32.to_le_bytes());
    f[0x48..0x4C].copy_from_slice(&8u32.to_le_bytes());
    assert!(f.as_save().unwrap().data().is_err());
    f[0x4C..0x50].copy_from_slice(&0x0400_0001u32.to_le_bytes());
    assert!(f.as_save().is_err());
}
