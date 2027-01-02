//! What the crates find in a ROM, as lines of text without any of its data: names, sizes and
//! SHA-256 digests. `tools/rom_digests.py` writes the same lines from other implementations.

use crate::sha256::sha256;
use cartnip::{
    blz,
    core::{open_file, Bytes, Source},
    ctr_romfs::{CtrRomfs, CtrRomfsExt, Dir},
    exefs::ExefsExt,
    gb::GbExt,
    gba::{GbaExt, ROM_BASE},
    gba_save, lz10,
    narc::NarcExt,
    ncch::NcchExt,
    ncsd::NcsdExt,
    nds::{Cpu, Language, NdsExt},
    sdat::{Kind, SdatExt},
    smdh::{self, SmdhExt},
};
use std::{borrow::Cow, collections::BTreeMap, error::Error, path::Path};

/// The lines of each listing, by its name.
#[derive(Default)]
pub struct Listings(BTreeMap<&'static str, Vec<String>>);

impl Listings {
    fn add(&mut self, name: &'static str, line: String) {
        self.0
            .entry(name)
            .or_default()
            .push(line.replace('\n', "\\n"));
    }

    /// Every listing as one text, its lines sorted.
    pub fn finish(self) -> BTreeMap<&'static str, String> {
        let text = |mut lines: Vec<String>| {
            lines.sort();
            lines.iter().flat_map(|l| [l, "\n"]).collect()
        };
        self.0.into_iter().map(|(n, l)| (n, text(l))).collect()
    }
}

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn read(platform: &str, path: &Path) -> Result<Listings> {
    let mut out = Listings::default();
    match platform {
        "gb" => gb(&std::fs::read(path)?, &mut out)?,
        "gba" => gba(&std::fs::read(path)?, &mut out)?,
        "nds" => nds(path, &mut out)?,
        "3ds" => ctr(path, &mut out)?,
        _ => return Err(format!("no such platform: {platform}").into()),
    }
    Ok(out)
}

fn text(bytes: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(bytes)
}

/// A size and a digest.
fn digest(data: &[u8]) -> String {
    format!("{}\t{}", data.len(), sha256(data))
}

fn gb(rom: &[u8], out: &mut Listings) -> Result<()> {
    let gb = rom.as_gb()?;
    let h = gb.header();
    // The ROM carries both checksums, so they also show that the right bytes were read.
    if h.checksum() != h.expected_checksum() || !h.has_logo() {
        return Err("the header checksum or the logo is wrong".into());
    }
    if h.global_checksum() != gb.expected_global_checksum()? {
        return Err("the global checksum is wrong".into());
    }
    if h.rom_size().map(|s| s as usize) != Some(rom.len()) {
        return Err("the header gives another size".into());
    }
    out.add("header", format!("title\t{}", text(h.title())));
    for (name, value) in [
        ("cgb", h.cgb_flag().into()),
        ("sgb", h.sgb_flag().into()),
        ("cartridge", h.cartridge_code().into()),
        ("rom", h.rom_size_code().into()),
        ("ram", h.ram_size_code().into()),
        ("licensee", h.old_licensee().into()),
        ("version", h.version().into()),
        ("checksum", h.checksum().into()),
        ("global checksum", h.global_checksum()),
    ] {
        out.add("header", format!("{name}\t{value}"));
    }
    Ok(())
}

fn gba(rom: &[u8], out: &mut Listings) -> Result<()> {
    let gba = rom.as_gba()?;
    let h = gba.header();
    if h.checksum() != h.expected_checksum() {
        return Err("the header checksum is wrong".into());
    }
    out.add("header", format!("title\t{}", text(h.title())));
    out.add("header", format!("code\t{}", text(&h.game_code())));
    out.add("header", format!("maker\t{}", text(&h.maker_code())));
    out.add("header", format!("version\t{}", h.version()));
    for l in gba_save::libraries(rom) {
        out.add(
            "save",
            format!("{}_V{:03}\t{}", l.kind.library(), l.version, l.offset),
        );
    }
    out.add("save", format!("clock\t{}", gba_save::has_rtc(rom)));

    // Graphics: whole tiles, at least 1 KiB, that something in the ROM points to.
    let mut targets: Vec<u32> = gba
        .find_pointers()?
        .map(|(_, p)| p)
        .filter(|p| p >> 24 <= 9 && p % 4 == 0)
        .collect();
    targets.sort_unstable();
    targets.dedup();
    for pointer in targets {
        let block = gba.resolve(pointer)?;
        let Some(&[0x10, a, b, c]) = block.first_chunk() else {
            continue;
        };
        let size = u32::from_le_bytes([a, b, c, 0]);
        if (0x400..=0x40000).contains(&size) && size % 0x20 == 0 {
            if let Ok(plain) = lz10::decompress(block) {
                out.add(
                    "lz10",
                    format!("{}\t{}", pointer - ROM_BASE, digest(&plain)),
                );
            }
        }
    }
    Ok(())
}

fn nds(path: &Path, out: &mut Listings) -> Result<()> {
    let rom = open_file(path)?.as_nds()?;
    let h = rom.header();
    if h.checksum() != h.expected_checksum() {
        return Err("the header checksum is wrong".into());
    }
    out.add("header", format!("title\t{}", text(h.title())));
    out.add("header", format!("code\t{}", text(&h.game_code())));
    out.add("header", format!("maker\t{}", text(&h.maker_code())));
    out.add("header", format!("unit\t{}", h.unit_code()));
    out.add("header", format!("version\t{}", h.version()));
    for (name, cpu) in [("arm9", Cpu::Arm9), ("arm7", Cpu::Arm7)] {
        let program = digest(&rom.program(cpu)?.read_all()?);
        let (entry, ram) = (h.entry_address(cpu), h.ram_address(cpu));
        out.add("programs", format!("{name}\t{entry}\t{ram}\t{program}"));
        for o in rom.overlays(cpu)? {
            let o = o?;
            out.add(
                "programs",
                format!(
                    "{name} overlay\t{}\t{}\t{}\t{}\t{}\t{}",
                    o.id, o.ram_address, o.ram_size, o.bss_size, o.file_id, o.compressed
                ),
            );
            if o.compressed {
                let plain = blz::decompress(&rom.file(o.file_id)?.read_all()?)?;
                out.add(
                    "blz",
                    format!("{name} overlay\t{}\t{}", o.id, digest(&plain)),
                );
            }
        }
    }
    if let Some(banner) = rom.banner()? {
        out.add(
            "banner",
            format!(
                "icon\t{}\t{}",
                digest(&banner.icon_tiles()?.read_all()?),
                digest(&banner.icon_palette()?.read_all()?)
            ),
        );
        for language in [
            Language::Japanese,
            Language::English,
            Language::French,
            Language::German,
            Language::Italian,
            Language::Spanish,
            Language::Chinese,
            Language::Korean,
        ] {
            if let Some(title) = banner.title(language)? {
                let title: String = title.collect();
                out.add("banner", format!("{language:?}\t{title}"));
            }
        }
    }
    for (path, id) in rom.names()?.files()? {
        // Looking the path up has to lead to the same file as the listing.
        let found = rom.file_by_path(&path)?.ok_or("a listed file is missing")?;
        if found.size() != rom.file(id)?.size() {
            return Err(format!("{path} leads to another file").into());
        }
        out.add("names", format!("{path}\t{id}"));
    }
    for id in 0..u16::try_from(rom.file_count())? {
        let file = rom.file(id)?;
        let data = file.read_all()?;
        out.add("files", format!("{id}\t{}", digest(&data)));
        inside(&id.to_string(), &data, out)?;
    }
    Ok(())
}

/// The archives, sounds and compressed files in a file of a DS ROM. `path` is how to get there: file
/// ids separated by `:`, and `>` for what a file decompresses to.
fn inside(path: &str, data: &[u8], out: &mut Listings) -> Result<()> {
    if data.starts_with(b"NARC") {
        let narc = data.as_narc()?;
        out.add("narc", format!("{path}\t{}", narc.len()));
        for (name, id) in narc.names()?.files()? {
            out.add("narc", format!("{path}:{id}\t{name}"));
        }
        for (i, file) in narc.files().enumerate() {
            let path = format!("{path}:{i}");
            out.add("narc", format!("{path}\t{}", digest(file?)));
            inside(&path, file?, out)?;
        }
    }
    if data.starts_with(b"SDAT") {
        let sdat = data.as_sdat()?;
        for kind in Kind::ALL {
            for i in 0..sdat.len(kind)? {
                let name = sdat.name(kind, i)?.map_or("-".into(), text);
                let file = sdat.entry(kind, i)?.map_or("-".into(), digest);
                let kind = kind as u32;
                out.add("sdat", format!("{path}\t{kind}\t{i}\t{name}\t{file}"));
            }
        }
    }
    // Any file can start with 0x10, so one that is not valid is not an error. With a size of 0 it is
    // not a compressed file that ndspy knows.
    if data.first() == Some(&0x10) && data.get(1..4).is_some_and(|size| size != [0; 3]) {
        if let Ok(plain) = lz10::decompress(data) {
            out.add("lz10", format!("{path}\t{}", digest(&plain)));
            if plain.starts_with(b"NARC") || plain.starts_with(b"SDAT") {
                inside(&format!("{path}>"), &plain, out)?;
            }
        }
    }
    Ok(())
}

fn ctr(path: &Path, out: &mut Listings) -> Result<()> {
    let card = open_file(path)?.as_ncsd()?;
    out.add("header", format!("media id\t{:016x}", card.media_id()));
    for index in 0..8 {
        let Some(partition) = card.partition(index)? else {
            continue;
        };
        let size = partition.size();
        let ncch = partition.as_ncch()?;
        out.add(
            "header",
            format!(
                "{index}\t{size}\t{:016x}\t{}",
                ncch.program_id(),
                text(ncch.product_code())
            ),
        );
        if let Some(exefs) = ncch.exefs()? {
            let exefs = exefs.as_exefs()?;
            for entry in exefs.entries() {
                let (name, data) = (text(entry.name()).into_owned(), exefs.data(&entry)?);
                let data = data.read_all()?;
                // The ExeFS has the digest of each of its files.
                if sha256(&data) != crate::sha256::hex(&entry.hash()) {
                    return Err(format!("{name} does not have the digest in its header").into());
                }
                out.add("exefs", format!("{index}\t{name}\t{}", digest(&data)));
                if name == ".code" && ncch.is_code_compressed()? {
                    out.add(
                        "blz",
                        format!("{index}\t{}", digest(&blz::decompress(&data)?)),
                    );
                }
                if data.starts_with(b"SMDH") {
                    titles(index, &data, out)?;
                }
            }
        }
        if let Some(romfs) = ncch.romfs()? {
            let romfs = romfs.as_ctr_romfs()?;
            files(&romfs, romfs.root(), &index.to_string(), out)?;
        }
    }
    Ok(())
}

fn titles(index: usize, data: &[u8], out: &mut Listings) -> Result<()> {
    use smdh::Language::*;
    let smdh = data.as_smdh()?;
    for (i, language) in [
        Japanese,
        English,
        French,
        German,
        Italian,
        Spanish,
        SimplifiedChinese,
        Korean,
        Dutch,
        Portuguese,
        Russian,
        TraditionalChinese,
    ]
    .into_iter()
    .enumerate()
    {
        let t = smdh.title(language)?;
        let line = format!("{index}\t{i}\t{}\t{}\t{}", t.short, t.long, t.publisher);
        out.add("smdh", line);
    }
    Ok(())
}

fn files<B: Bytes>(romfs: &CtrRomfs<B>, dir: Dir, path: &str, out: &mut Listings) -> Result<()> {
    for file in romfs.files(dir)? {
        let data = romfs.data(file)?;
        let data = data.read_all()?;
        let name = romfs.file_name(file)?;
        out.add("romfs", format!("{path}/{name}\t{}", digest(&data)));
    }
    for dir in romfs.dirs(dir)? {
        files(romfs, dir, &format!("{path}/{}", romfs.dir_name(dir)?), out)?;
    }
    Ok(())
}
