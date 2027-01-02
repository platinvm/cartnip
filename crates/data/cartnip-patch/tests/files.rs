//! The IPS and BPS patches were written by Floating IPS (commit ff216a7) and the UPS patches by
//! `tools/fixtures/patch.py`, which had Flips apply each one, forwards and backwards, before keeping it:
//! see there. `patch_damage.*.flips` says what Flips did with each damaged copy of one small patch.
//! Not tried on real patches or ROMs.

use cartnip_core::{Confidence, Error, Probe};
use cartnip_patch::{crc32, Kind, Patch, PatchExt};

macro_rules! file {
    ($($name:expr),+) => {
        include_bytes!(concat!("../../../../testdata/", $($name),+)) as &[u8]
    };
}

/// Name, source, target and the patches that exist for them.
type Case = (
    &'static str,
    &'static [u8],
    &'static [u8],
    Vec<(Kind, &'static [u8])>,
);

fn cases() -> Vec<Case> {
    macro_rules! case {
        ($n:literal, $($ext:literal $kind:ident),*) => {
            ($n, file!("patch_", $n, ".src"), file!("patch_", $n, ".tgt"),
             vec![$((Kind::$kind, file!("patch_", $n, ".", $ext))),*])
        };
    }
    vec![
        case!("edits", "ips" Ips, "bps" Bps, "bpl" Bps, "ups" Ups),
        case!("runs", "ips" Ips, "bps" Bps, "bpl" Bps, "ups" Ups),
        case!("grown", "ips" Ips, "bps" Bps, "bpl" Bps, "ups" Ups),
        case!("shrunk", "ips" Ips, "bps" Bps, "bpl" Bps, "ups" Ups),
        case!("moved", "ips" Ips, "bps" Bps, "bpl" Bps, "ups" Ups),
        case!("big", "ips" Ips, "bps" Bps, "ups" Ups),
    ]
}

#[test]
fn applies_what_flips_wrote() {
    for (name, source, target, patches) in cases() {
        for (kind, bytes) in patches {
            let patch = bytes
                .as_patch()
                .unwrap_or_else(|e| panic!("{name} {kind:?}: {e}"));
            assert_eq!(patch.kind(), kind);
            assert_eq!(Patch::probe(&bytes), Confidence::Certain);
            assert_eq!(patch.apply(source).unwrap(), target, "{name} {kind:?}");
            if kind != Kind::Ips {
                assert_eq!(patch.source_size(), Some(source.len() as u64));
                assert_eq!(patch.target_size(), Some(target.len() as u64));
                let crc = patch.checksums().unwrap();
                assert_eq!((crc[0], crc[1]), (crc32(source), crc32(target)));
            }
            if kind == Kind::Ups {
                assert_eq!(patch.apply(target).unwrap(), source, "{name} backwards");
            }
        }
    }
}

#[test]
fn ips_cut_and_growth() {
    let shrunk = file!("patch_shrunk.ips").as_patch().unwrap();
    assert_eq!(shrunk.cut(), Some(1800));
    assert_eq!(file!("patch_edits.ips").as_patch().unwrap().cut(), None);
    assert_eq!(
        file!("patch_grown.ips")
            .as_patch()
            .unwrap()
            .apply(file!("patch_grown.src"))
            .unwrap()
            .len(),
        3533
    );
}

#[test]
fn the_wrong_source_is_refused() {
    let (source, target) = (file!("patch_edits.src"), file!("patch_edits.tgt"));
    for bytes in [
        file!("patch_edits.bps"),
        file!("patch_edits.bpl"),
        file!("patch_edits.ups"),
    ] {
        let patch = bytes.as_patch().unwrap();
        let mut wrong = source.to_vec();
        wrong[1000] ^= 1;
        assert!(matches!(patch.apply(&wrong), Err(Error::Invalid(_))));
        assert!(matches!(patch.apply(&source[1..]), Err(Error::Invalid(_))));
        // The checksum check can be skipped, the size check cannot.
        assert!(patch.apply_with(&wrong, 1 << 20, false).is_ok());
        assert!(patch.apply_with(&source[1..], 1 << 20, false).is_err());
    }
    // The target is not a source for BPS, and a UPS patch applied to it goes backwards.
    assert!(file!("patch_edits.bps")
        .as_patch()
        .unwrap()
        .apply(target)
        .is_err());
}

#[test]
fn metadata() {
    let patch = file!("patch_meta.bps").as_patch().unwrap();
    assert_eq!(patch.metadata().unwrap().unwrap(), b"<bps>hello</bps>");
    assert_eq!(
        patch.apply(file!("patch_edits.src")).unwrap(),
        file!("patch_edits.tgt")
    );
    assert!(file!("patch_edits.ips")
        .as_patch()
        .unwrap()
        .metadata()
        .unwrap()
        .is_none());
}

#[test]
fn not_a_patch() {
    for bytes in [
        &b""[..],
        b"PATC",
        b"BPS",
        b"XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX",
    ] {
        assert!(bytes.as_patch().is_err());
        assert_eq!(Patch::probe(&bytes), Confidence::No);
    }
}

fn put_crc(mut patch: Vec<u8>) -> Vec<u8> {
    let n = patch.len();
    if n >= 4 {
        let crc = crc32(&patch[..n - 4]);
        patch[n - 4..].copy_from_slice(&crc.to_le_bytes());
    }
    patch
}

/// What Flips said for each change, in the order the script made them: what this crate says must be the same.
#[test]
fn damaged_patches_like_flips() {
    let source = file!("patch_damage.src");
    let mut differences = Vec::new();
    for (ext, p, said) in [
        (
            "ips",
            file!("patch_damage.ips"),
            include_str!("../../../../testdata/patch_damage.ips.flips"),
        ),
        (
            "bps",
            file!("patch_damage.bps"),
            include_str!("../../../../testdata/patch_damage.bps.flips"),
        ),
        (
            "ups",
            file!("patch_damage.ups"),
            include_str!("../../../../testdata/patch_damage.ups.flips"),
        ),
    ] {
        let mut variants = Vec::new();
        for i in 0..p.len() {
            let mut values = vec![0, 1, 0x7F, 0x80, 0xFF, p[i] ^ 0x55];
            values.sort_unstable();
            values.dedup();
            for v in values.into_iter().filter(|&v| v != p[i]) {
                let mut q = p.to_vec();
                q[i] = v;
                variants.push(if ext == "ips" { q } else { put_crc(q) });
            }
        }
        variants.extend((0..p.len()).map(|n| p[..n].to_vec()));
        assert_eq!(variants.len(), said.lines().count(), "{ext}");
        for (q, line) in variants.iter().zip(said.lines()) {
            let ours = match q
                .as_patch()
                .and_then(|patch| patch.apply_with(source, 1 << 25, true))
            {
                Ok(out) => format!("ok {:08x}", crc32(&out)),
                Err(_) => "err".to_string(),
            };
            if ours != line {
                differences.push(format!("{ext}: {line} / {ours}"));
            }
        }
    }
    assert!(
        differences.is_empty(),
        "{} differences, first: {:?}",
        differences.len(),
        differences
    );
}

/// Every byte of each patch damaged without putting the checksum right, and every length cut: an error or a
/// result, and nothing larger than the limit.
#[test]
fn damage_never_panics() {
    let source = file!("patch_damage.src");
    for p in [
        file!("patch_damage.ips"),
        file!("patch_damage.bps"),
        file!("patch_damage.ups"),
    ] {
        for i in 0..p.len() {
            for v in [0, 1, 0x7F, 0x80, 0xFF, p[i] ^ 0x55] {
                let mut q = p.to_vec();
                q[i] = v;
                if let Ok(patch) = q.as_patch() {
                    if let Ok(out) = patch.apply_with(source, 1 << 20, false) {
                        assert!(out.len() <= 1 << 20);
                    }
                }
            }
        }
        for n in 0..p.len() {
            let _ = p[..n]
                .as_patch()
                .map(|patch| patch.apply_with(source, 1 << 20, false));
        }
    }
}

fn number(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let x = (n & 0x7F) as u8;
        n >>= 7;
        if n == 0 {
            out.push(0x80 | x);
            return out;
        }
        out.push(x);
        n -= 1;
    }
}

/// A BPS patch with these sizes and actions and the checksums of an empty source and a zeroed target left
/// wrong: only the structure is read before they are checked.
fn bps(source: u64, target: u64, actions: &[u8]) -> Vec<u8> {
    let mut p = b"BPS1".to_vec();
    for n in [source, target, 0] {
        p.extend(number(n));
    }
    p.extend(actions);
    p.extend([0; 12]);
    put_crc(p)
}

#[test]
fn a_patch_that_claims_a_lot_costs_little() {
    // 40 bytes that claim 2^40 bytes, or 400 MB, and then say nothing or little.
    for (claim, actions) in [
        (1u64 << 40, &b""[..]),
        (400 << 20, b""),
        (400 << 20, &number(7 << 2)[..]),
    ] {
        let p = bps(0, claim, actions);
        let patch = p.as_patch().unwrap();
        assert!(patch.apply_with(b"", 1 << 30, false).is_err());
    }
    // A SourceRead of the whole claim, and a TargetCopy of itself, are refused, not followed.
    let p = bps(0, 1 << 20, &number(((1 << 20) - 1) << 2));
    assert!(p
        .as_patch()
        .unwrap()
        .apply_with(b"", 1 << 30, false)
        .is_err());
    // Copying from the part of the target that is written, one byte, many times: exactly as long as asked.
    let mut actions = number(1 << 2 | 1);
    actions.extend([7, 7]);
    actions.extend(number(((1 << 16) - 3) << 2 | 3));
    actions.extend(number(0));
    let p = bps(0, 1 << 16, &actions);
    let out = p
        .as_patch()
        .unwrap()
        .apply_with(b"", 1 << 20, false)
        .unwrap();
    assert_eq!(out.len(), 1 << 16);
    assert!(out.iter().all(|&b| b == 7));
    assert!(p.as_patch().unwrap().apply_with(b"", 100, false).is_err());
}

#[test]
fn extreme_offsets_and_numbers_are_errors() {
    // A SourceCopy (or TargetCopy) whose offset puts the position at i64::MAX, then a length of 1.
    for kind in [2u64, 3] {
        let mut actions = number(kind);
        actions.extend(number((i64::MAX as u64) << 1));
        let p = bps(4, 1, &actions);
        assert!(p
            .as_patch()
            .unwrap()
            .apply_with(b"abcd", 1 << 20, false)
            .is_err());
        let mut actions = number(kind);
        actions.extend(number(u64::MAX >> 1 << 1));
        let p = bps(4, 1, &actions);
        assert!(p
            .as_patch()
            .unwrap()
            .apply_with(b"abcd", 1 << 20, false)
            .is_err());
    }
    // A number of more than ten bytes, whose value does not fit in 64 bits, is refused, not wrapped.
    let mut p = b"BPS1".to_vec();
    p.extend([0x00; 12]);
    p.push(0x80);
    p.extend([0; 3]);
    p.extend([0; 12]);
    assert!(put_crc(p).as_patch().is_err());
    let mut p = b"UPS1".to_vec();
    p.extend([0x7F; 11]);
    p.push(0xFF);
    p.extend([0x80; 1]);
    p.extend([0; 12]);
    assert!(put_crc(p).as_patch().is_err());
}
