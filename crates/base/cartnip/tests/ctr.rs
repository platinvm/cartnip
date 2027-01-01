//! Several formats at once: a 3DS title (`nested.cia`) and a cartridge image (`nested.cci`) around
//! one program, which pyctr 0.7.6 unpacked again. Its ExeFS holds compressed code and an SMDH, its
//! RomFS a BCSTM and a SARC (written and read back by oead 1.3.0) with compressed files in it.
//! What comes out is compared with what went in, and with what pyctr, texture2ddecoder and
//! vgmstream made of it (`tools/make_fixtures.py`). Not tried on real files.

#![cfg(all(
    feature = "cia",
    feature = "ncsd",
    feature = "ncch",
    feature = "exefs",
    feature = "smdh",
    feature = "ctr-romfs",
    feature = "sarc",
    feature = "blz",
    feature = "lz11",
    feature = "etc1",
    feature = "bcstm"
))]

use cartnip::{
    bcstm::BcstmExt,
    cia::CiaExt,
    core::Result,
    ctr_romfs::CtrRomfsExt,
    exefs::ExefsExt,
    ncch::NcchExt,
    ncsd::NcsdExt,
    sarc::SarcExt,
    smdh::{Language, SmdhExt},
};

macro_rules! data {
    ($name:literal) => {
        include_bytes!(concat!("../../../../testdata/", $name)).as_slice()
    };
}

const TITLE: &[u8] = data!("nested.cia");
const CARTRIDGE: &[u8] = data!("nested.cci");

/// The program, found both ways.
fn programs() -> [&'static [u8]; 2] {
    let cia = TITLE.as_cia().unwrap();
    let content = cia.contents().unwrap().next().unwrap().unwrap();
    let partition = CARTRIDGE.as_ncsd().unwrap().partition(0).unwrap().unwrap();
    [content.data, partition]
}

#[test]
fn both_hold_the_same_program() {
    let [from_title, from_cartridge] = programs();
    assert_eq!(from_title, from_cartridge);
    assert!(TITLE.as_ptr_range().contains(&from_title.as_ptr()));
}

#[test]
fn icon_and_titles() {
    for program in programs() {
        let exefs = program.as_ncch().unwrap().exefs().unwrap().unwrap();
        let icon = exefs.as_exefs().unwrap().file("icon").unwrap().unwrap();
        assert_eq!(icon, data!("test.smdh"));
        let smdh = icon.as_smdh().unwrap();
        let title = smdh.title(Language::English).unwrap();
        let line = include_str!("../../../../testdata/test.smdh.fields")
            .lines()
            .nth(1)
            .unwrap();
        assert!(line.starts_with(&format!("English\t{}\t", title.short)));
        // pyctr rounds down where the crate repeats bits, so compare the 5 or 6 stored bits.
        let stored = |p: &[u8]| [p[0] >> 3, p[1] >> 2, p[2] >> 3];
        let ours = smdh.large_icon().unwrap();
        let theirs = data!("test.smdh.large.rgb").chunks(3);
        assert_eq!(ours.len(), theirs.len());
        assert!(ours.iter().zip(theirs).all(|(a, b)| stored(a) == stored(b)));
    }
}

#[test]
fn compressed_code() {
    for program in programs() {
        let ncch = program.as_ncch().unwrap();
        assert!(ncch.is_code_compressed().unwrap());
        let exefs = ncch.exefs().unwrap().unwrap().as_exefs().unwrap();
        let code = exefs.file(".code").unwrap().unwrap();
        assert_eq!(cartnip::blz::decompress(code).unwrap(), data!("plain.bin"));
    }
}

#[test]
fn files_in_an_archive_in_the_file_system() {
    for program in programs() {
        let romfs = program.as_ncch().unwrap().romfs().unwrap().unwrap();
        let romfs = romfs.as_ctr_romfs().unwrap();
        let archive = romfs.file("archive.sarc").unwrap().unwrap();
        let archive = archive.as_sarc().unwrap();

        let packed = archive.file("data/forms.lz11").unwrap().unwrap();
        assert_eq!(
            cartnip::lz11::decompress(packed).unwrap(),
            data!("forms.bin")
        );

        let blocks = archive.file("data/etc1.blocks").unwrap().unwrap();
        assert_eq!(blocks.len(), 64);
        for (block, expected) in blocks.chunks(8).zip(data!("etc1.rgb").chunks(48)) {
            let bits = u64::from_be_bytes(block.try_into().unwrap());
            assert_eq!(cartnip::etc1::decode_block(bits).concat(), expected);
        }
    }
}

#[test]
fn sound_in_the_file_system() {
    for program in programs() {
        let romfs = program.as_ncch().unwrap().romfs().unwrap().unwrap();
        let music = romfs.as_ctr_romfs().unwrap().file("music.bcstm").unwrap();
        let music = music.unwrap().as_bcstm().unwrap();
        let channels = usize::from(music.channel_count());
        for c in 0..channels {
            let expected: Vec<i16> = data!("whole.bcstm.pcm")
                .chunks(2)
                .skip(c)
                .step_by(channels)
                .map(|b| i16::from_le_bytes([b[0], b[1]]))
                .collect();
            assert_eq!(music.decode(c as u8).unwrap(), expected);
        }
    }
}

/// Follows a program as far as it goes. Errors are fine; panics are not.
fn walk(program: &[u8]) -> Result<()> {
    let ncch = program.as_ncch()?;
    let _ = ncch.is_code_compressed();
    if let Ok(Some(exefs)) = ncch.exefs() {
        let exefs = exefs.as_exefs()?;
        if let Ok(Some(code)) = exefs.file(".code") {
            let _ = cartnip::blz::decompress(code);
        }
        if let Ok(Some(icon)) = exefs.file("icon") {
            let _ = icon.as_smdh().and_then(|s| s.large_icon());
        }
    }
    if let Some(romfs) = ncch.romfs()? {
        let romfs = romfs.as_ctr_romfs()?;
        if let Ok(Some(archive)) = romfs.file("archive.sarc") {
            let packed = archive.as_sarc()?.file("data/forms.lz11")?;
            let _ = packed.map(cartnip::lz11::decompress);
        }
        if let Ok(Some(music)) = romfs.file("music.bcstm") {
            let _ = music.as_bcstm()?.decode(0);
        }
    }
    Ok(())
}

fn walk_title(data: &[u8]) -> Result<()> {
    for content in data.as_cia()?.contents()? {
        walk(content?.data)?;
    }
    Ok(())
}

fn walk_cartridge(data: &[u8]) -> Result<()> {
    data.as_ncsd()?.partition(0)?.map_or(Ok(()), walk)
}

#[test]
fn damaged_and_cut_files() {
    type Walk = fn(&[u8]) -> Result<()>;
    let files: [(&[u8], Walk); 2] = [(TITLE, walk_title), (CARTRIDGE, walk_cartridge)];
    for (original, walk) in files {
        walk(original).unwrap();
        let mut data = original.to_vec();
        for at in (0..data.len()).step_by(11) {
            data[at] ^= 0xFF;
            let _ = walk(&data);
            data[at] = original[at];
        }
        for cut in (0..original.len()).step_by(89) {
            let _ = walk(&original[..cut]);
        }
    }
}
