//! `test.cxi` and `test.cfa` are synthetic. pyctr 0.7.6 read them back in `tools/make_fixtures.py` and
//! wrote what it found to `*.fields`: product code, program id, whether the header calls the contents
//! encrypted, and the offset and size of each section. The tests compare the crate with that. pyctr
//! ignores the media unit size and the flag for compressed code, so those are checked against the
//! fixture script only. Not tried on real files, and nothing is decrypted.

use cartnip_core::{Confidence, Probe};
use cartnip_ncch::{Ncch, NcchExt};

const CXI: &[u8] = include_bytes!("../../../../testdata/test.cxi");
const CFA: &[u8] = include_bytes!("../../../../testdata/test.cfa");
const CXI_FIELDS: &str = include_str!("../../../../testdata/test.cxi.fields");
const CFA_FIELDS: &str = include_str!("../../../../testdata/test.cfa.fields");

/// The numbers on the line that starts with `name`.
fn numbers(fields: &str, name: &str) -> Vec<u64> {
    let line = fields
        .lines()
        .find(|line| line.split(' ').next() == Some(name))
        .unwrap();
    line.split(' ')
        .skip(1)
        .map(|v| v.parse().unwrap())
        .collect()
}

/// Where `part` is inside `whole`, and how long it is, or `(0, 0)` when it is missing.
fn place(whole: &[u8], part: Option<&[u8]>) -> Vec<u64> {
    match part {
        Some(part) => {
            let at = part.as_ptr() as usize - whole.as_ptr() as usize;
            vec![at as u64, part.len() as u64]
        }
        None => vec![0, 0],
    }
}

fn compare(file: &[u8], fields: &str) {
    let ncch = file.as_ncch().unwrap();
    let text = |name: &str| {
        fields
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .unwrap()
            .trim()
    };
    assert_eq!(ncch.product_code(), text("product_code").as_bytes());
    assert_eq!(ncch.program_id(), numbers(fields, "program_id")[0]);
    assert_eq!(
        u64::from(ncch.is_marked_encrypted()),
        numbers(fields, "marked_encrypted")[0]
    );
    assert_eq!(&ncch.maker_code(), b"00");
    assert_eq!(
        place(file, ncch.plain_region().unwrap()),
        numbers(fields, "plain")
    );
    assert_eq!(place(file, ncch.logo().unwrap()), numbers(fields, "logo"));
    assert_eq!(place(file, ncch.exefs().unwrap()), numbers(fields, "exefs"));
    assert_eq!(place(file, ncch.romfs().unwrap()), numbers(fields, "romfs"));
    assert_eq!(
        ncch.exefs().unwrap().is_some(),
        numbers(fields, "has_exefs")[0] == 1
    );
    // pyctr counts the access descriptor after the extended header, the crate only the header.
    let extended = place(file, ncch.extended_header().unwrap());
    assert_eq!(extended[0], numbers(fields, "extended_header")[0]);
}

#[test]
fn program_like_pyctr() {
    compare(CXI, CXI_FIELDS);
    let ncch = CXI.as_ncch().unwrap();
    assert_eq!(ncch.extended_header().unwrap().unwrap().len(), 0x400);
    assert!(ncch.is_code_compressed().unwrap());
    assert!(ncch.exefs().unwrap().unwrap().starts_with(b".code"));
    assert!(ncch.romfs().unwrap().unwrap().starts_with(b"IVFC"));
    assert!(ncch
        .plain_region()
        .unwrap()
        .unwrap()
        .starts_with(b"plain text"));
    assert_eq!(ncch.logo().unwrap().unwrap()[..3], [0, 1, 2]);
}

#[test]
fn data_archive_like_pyctr() {
    compare(CFA, CFA_FIELDS);
    let ncch = CFA.as_ncch().unwrap();
    assert!(ncch.is_marked_encrypted());
    assert!(ncch.extended_header().unwrap().is_none());
    assert!(ncch.exefs().unwrap().is_none());
    // No extended header means no code, so nothing is compressed.
    assert_eq!(ncch.is_code_compressed(), Ok(false));
}

#[test]
fn missing_data_is_an_error() {
    let ncch = (&CXI[..0x1000]).as_ncch().unwrap();
    assert!(ncch.romfs().is_err());
    assert!((&CXI[..0x1FF]).as_ncch().is_err());
    assert!(b"".as_ncch().is_err());
    assert!(include_bytes!("../../../../testdata/sprite4.nclr")
        .as_ncch()
        .is_err());
}

#[test]
fn a_signature_alone_is_not_certain() {
    let mut file = vec![0; 0x200];
    file[0x100..0x104].copy_from_slice(b"NCCH");
    assert_eq!(Ncch::probe(&&file[..]), Confidence::Likely);
    assert_eq!(Ncch::probe(&CXI), Confidence::Certain);
    assert_eq!(Ncch::probe(&CFA), Confidence::Certain);
}

#[test]
fn the_media_unit_size_scales_sections() {
    // Bit 6 of the flags doubles the unit: the ExeFS, which starts at unit 7, moves to 7 * 0x400.
    let mut file = CXI.to_vec();
    file.resize(0x4000 * 2, 0);
    file[0x18E] = 1;
    let ncch = file.as_ncch().unwrap();
    let exefs = ncch.exefs().unwrap().unwrap();
    assert_eq!(exefs.as_ptr() as usize - file.as_ptr() as usize, 7 * 0x400);
    assert_eq!(exefs.len(), 3 * 0x400);
    file[0x18E] = 0xFF; // capped, so a huge shift cannot overflow
    assert!(file.as_ncch().unwrap().exefs().is_err());
}

/// Reads everything the crate offers. Errors are fine, panics and big allocations are not.
fn use_it(data: &[u8]) {
    let _ = Ncch::probe(&data);
    let Ok(ncch) = data.as_ncch() else { return };
    let _ = (
        ncch.program_id(),
        ncch.product_code(),
        ncch.is_marked_encrypted(),
    );
    let _ = ncch.is_code_compressed();
    for part in [
        ncch.extended_header(),
        ncch.plain_region(),
        ncch.logo(),
        ncch.exefs(),
        ncch.romfs(),
    ] {
        if let Ok(Some(part)) = part {
            assert!(part.len() <= data.len());
        }
    }
}

#[test]
fn every_byte_damaged_and_every_length_cut() {
    for file in [CXI, CFA] {
        // Sections hold data the crate never reads, so damage the header and sample the rest.
        for i in (0..file.len()).filter(|&i| i < 0x400 || i % 97 == 0) {
            for value in [0x00, 0x01, 0x7F, 0x80, 0xFF, file[i] ^ 0x55] {
                let mut damaged = file.to_vec();
                damaged[i] = value;
                use_it(&damaged);
            }
        }
        for len in 0..=file.len() {
            use_it(&file[..len]);
        }
    }
}
