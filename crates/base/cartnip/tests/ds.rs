//! Several formats at once: `nested.nds`, a DS ROM that ndspy 4.2.0 wrote and read back, holds a
//! NARC with compressed graphics and a model, an SDAT with a wave archive, and an ARM9 program
//! compressed backwards. What comes out is compared with what went in, and with what ndspy and
//! audioop made of it (`tools/make_fixtures.py`). Not tried on real ROMs.

#![cfg(all(
    feature = "nds",
    feature = "narc",
    feature = "cx",
    feature = "blz",
    feature = "nclr",
    feature = "ncgr",
    feature = "nscr",
    feature = "nsbtx",
    feature = "nsbmd",
    feature = "sdat",
    feature = "swar"
))]

use cartnip::{
    core::{Bytes, Result},
    cx::CxExt,
    narc::NarcExt,
    ncgr::NcgrExt,
    nclr::NclrExt,
    nds::{Cpu, NdsExt},
    nsbmd::NsbmdExt,
    nsbtx::NsbtxExt,
    nscr::NscrExt,
    sdat::{Kind, SdatExt},
    swar::SwarExt,
};

macro_rules! data {
    ($name:literal) => {
        include_bytes!(concat!("../../../../testdata/", $name)).as_slice()
    };
}

const ROM: &[u8] = data!("nested.nds");

/// ndspy leaves the colour of transparent pixels at 0, we keep the palette's.
fn like_ndspy(ours: Vec<u8>, theirs: &[u8]) {
    assert_eq!(ours.len(), theirs.len());
    for (a, b) in ours.chunks(4).zip(theirs.chunks(4)) {
        assert_eq!(a[3], b[3]);
        assert!(b[3] == 0 || a == b);
    }
}

/// A file of the NARC in the ROM, by name. It is a slice of whatever the ROM is.
fn member<B: Bytes>(rom: B, name: &str) -> Result<B> {
    let archive = rom.as_nds()?.file_by_path("data/graphics.narc")?;
    let narc = archive
        .ok_or(cartnip::core::Error::Invalid("no such file"))?
        .as_narc()?;
    let id = match narc.names()?.find(name)? {
        Some(cartnip::narc::Target::File(id)) => id,
        _ => return Err(cartnip::core::Error::Invalid("no such file")),
    };
    narc.file(id.into())
}

#[test]
fn files_are_slices_of_the_rom() {
    let nscr = member(ROM, "sprite.nscr").unwrap();
    assert_eq!(nscr, data!("sprite.nscr"));
    assert!(ROM.as_ptr_range().contains(&nscr.as_ptr()));
}

#[test]
fn compressed_graphics_make_the_picture_ndspy_draws() {
    let palette = member(ROM, "sprite8.nclr.lz")
        .unwrap()
        .decompress()
        .unwrap();
    let tiles = member(ROM, "sprite8.ncgr.lz")
        .unwrap()
        .decompress()
        .unwrap();
    assert_eq!(palette, data!("sprite8.nclr"));
    let colors = palette[..].as_nclr().unwrap().palette(0).unwrap().unwrap();
    let image = tiles[..].as_ncgr().unwrap().to_image(3).unwrap();
    like_ndspy(image.to_rgba8(&colors).unwrap(), data!("tiles8.rgba"));

    // The same at 4 bits per pixel, not compressed.
    let colors = member(ROM, "sprite4.nclr").unwrap().as_nclr().unwrap();
    let colors = colors.palette(0).unwrap().unwrap();
    let tiles = member(ROM, "sprite4.ncgr").unwrap().as_ncgr().unwrap();
    let image = tiles.to_image(4).unwrap();
    like_ndspy(image.to_rgba8(&colors).unwrap(), data!("tiles4.rgba"));

    let screen = member(ROM, "sprite.nscr").unwrap().as_nscr().unwrap();
    for (i, f) in data!("map.fields").chunks(5).enumerate() {
        let entry = screen.get(i).unwrap();
        assert_eq!(entry.tile(), u16::from_le_bytes([f[0], f[1]]));
        assert_eq!(entry.palette(), f[4]);
    }
}

#[test]
fn a_model_and_textures_from_the_archive() {
    let model = member(ROM, "model.nsbmd").unwrap().as_nsbmd().unwrap();
    let model = model.models().unwrap().next().unwrap().unwrap();
    let mut bytes = Vec::new();
    for group in model.mesh().unwrap().groups {
        for v in group.vertices {
            for value in v.position.into_iter().chain(v.normal).chain(v.uv) {
                bytes.extend(value.to_bits().to_le_bytes());
            }
            bytes.extend(v.color);
            bytes.push(group.material.unwrap() as u8);
        }
    }
    assert!(bytes == data!("model.vertices"));

    // Decoding is compared with ndspy in `cartnip-nsbtx`; here it must not change by nesting.
    let nested = member(ROM, "textures.nsbtx").unwrap().as_nsbtx().unwrap();
    let alone = data!("textures.nsbtx").as_nsbtx().unwrap();
    assert_eq!(nested.textures().len(), 7);
    for (a, b) in nested
        .textures()
        .textures()
        .zip(alone.textures().textures())
    {
        let (a, b) = (a.unwrap(), b.unwrap());
        let decode = |file: &cartnip::nsbtx::Nsbtx<&[u8]>, texture| {
            let palette = file.textures().guess_palette(texture).unwrap();
            file.textures().decode(texture, palette.as_ref()).unwrap()
        };
        assert_eq!(decode(&nested, &a), decode(&alone, &b));
    }
}

#[test]
fn any_compression_in_the_archive() {
    for (name, plain) in [
        ("runs.rle", data!("runs.bin")),
        ("small.huff8", data!("small.bin")),
    ] {
        assert_eq!(member(ROM, name).unwrap().decompress().unwrap(), plain);
    }
}

#[test]
fn the_program_is_compressed_backwards() {
    let arm9 = ROM.as_nds().unwrap().program(Cpu::Arm9).unwrap();
    assert_eq!(cartnip::blz::decompress(arm9).unwrap(), data!("plain.bin"));
}

#[test]
fn a_wave_from_the_sound_archive() {
    let rom = ROM.as_nds().unwrap();
    let sdat = rom.file_by_path("sound/sound.sdat").unwrap().unwrap();
    let sdat = sdat.as_sdat().unwrap();
    assert_eq!(sdat.len(Kind::WaveArchive).unwrap(), 1);
    // The archive's entry begins with the id of its file.
    let entry = sdat.entry(Kind::WaveArchive, 0).unwrap().unwrap();
    assert_eq!(entry, data!("waves.swar"));
    let wave = entry.as_swar().unwrap().get(0).unwrap();
    let expected: Vec<i16> = data!("wave.pcm")
        .chunks(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    assert_eq!(wave.decode().unwrap(), expected);
}

#[cfg(feature = "std")]
#[test]
fn the_same_from_a_file_on_disk() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../testdata/nested.nds");
    let rom = cartnip::core::open_file(path).unwrap();
    let packed = member(rom, "sprite8.nclr.lz").unwrap();
    assert_eq!(
        packed.read_all().unwrap().decompress().unwrap(),
        data!("sprite8.nclr")
    );
}

/// Follows the ROM as far as it goes. Errors are fine; panics are not.
fn walk(rom: &[u8]) {
    for name in ["sprite8.nclr.lz", "sprite8.ncgr.lz", "runs.rle"] {
        let Ok(Ok(plain)) = member(rom, name).map(CxExt::decompress) else {
            continue;
        };
        if let Ok(tiles) = plain[..].as_ncgr() {
            let _ = tiles.to_image(3);
        }
    }
    let Ok(nds) = rom.as_nds() else { return };
    let _ = nds.program(Cpu::Arm9).map(cartnip::blz::decompress);
    if let Ok(Some(sound)) = nds.file_by_path("sound/sound.sdat") {
        let entry = sound.as_sdat().and_then(|s| s.entry(Kind::WaveArchive, 0));
        if let Ok(Some(entry)) = entry {
            let _ = entry.as_swar().and_then(|w| w.get(0)?.decode());
        }
    }
}

#[test]
fn damaged_and_cut_roms() {
    let mut rom = ROM.to_vec();
    for at in (0..rom.len()).step_by(11) {
        rom[at] ^= 0xFF;
        walk(&rom);
        rom[at] = ROM[at];
    }
    for cut in (0..ROM.len()).step_by(89) {
        walk(&ROM[..cut]);
    }
}
