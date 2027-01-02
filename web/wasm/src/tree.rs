//! What is inside what.

use crate::{blob, json, Blob};
use cartnip::{
    bclim::Bclim,
    blz,
    cia::{Cia, CiaExt},
    core::{Bytes, Confidence, Error, Probe, Result, Source, View},
    ctr_romfs::{CtrRomfs, CtrRomfsExt, Dir},
    cx,
    darc::DarcExt,
    exefs::{Exefs, ExefsExt},
    garc::GarcExt,
    gb::Gb,
    gba::{Gba, GbaExt},
    narc::NarcExt,
    ncch::{Ncch, NcchExt},
    ncsd::{Ncsd, NcsdExt},
    nds::{Cpu, Nds, NdsExt},
    sarc::SarcExt,
    sdat::{Kind as Sound, SdatExt},
};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

/// The largest file that is decompressed.
const LARGEST: u64 = 32 << 20;
/// Files decompressed that are kept, as opening one file inside another asks for the same again.
const KEPT: usize = 32;
/// How much is decompressed to tell what the files of a list are. Past it they are told when opened.
const LOOKED_AT: u64 = 16 << 20;

/// A file, and what it was found to be.
#[derive(Clone)]
pub struct File {
    /// After decompression.
    pub data: Blob,
    pub kind: &'static str,
    /// The name of the compression, and the size with it.
    pub packed: Option<(&'static str, u64)>,
}

/// A file as its container has it.
struct Child {
    key: String,
    /// With `/` between folders.
    name: String,
    data: Blob,
    /// For compression that nothing in the file tells.
    blz: bool,
}

pub struct Rom {
    data: Blob,
    unpacked: RefCell<Vec<(String, File)>>,
}

fn probe<F: Probe<Blob>>(data: &Blob) -> bool {
    F::probe(data) >= Confidence::Likely
}

type Check = fn(&Blob) -> bool;

/// What a file is. `root` is for the formats that have no magic number, and are only ROMs.
fn kind(data: &Blob, root: bool) -> &'static str {
    if root {
        let roms: [(&str, Check); 6] = [
            ("nds", probe::<Nds<Blob>>),
            ("gba", probe::<Gba<Blob>>),
            ("gb", probe::<Gb<Blob>>),
            ("ncsd", probe::<Ncsd<Blob>>),
            ("ncch", probe::<Ncch<Blob>>),
            ("cia", probe::<Cia<Blob>>),
        ];
        if let Some((name, _)) = roms.iter().find(|(_, probe)| probe(data)) {
            return name;
        }
    }
    let by_magic = match &data.array_at::<4>(0).unwrap_or_default() {
        b"NARC" => "narc",
        b"SDAT" => "sdat",
        b"SWAR" => "swar",
        b"CRAG" => "garc",
        b"darc" => "darc",
        b"SARC" => "sarc",
        b"RGCN" => "ncgr",
        b"RLCN" => "nclr",
        b"RCSN" => "nscr",
        b"RECN" => "ncer",
        b"RNAN" => "nanr",
        b"RTFN" => "nftr",
        b"BTX0" => "nsbtx",
        b"BMD0" => "nsbmd",
        b"BCA0" => "nsbca",
        b"BTA0" => "nsbta",
        b"BTP0" => "nsbtp",
        b"BMA0" => "nsbma",
        b"BVA0" => "nsbva",
        b"STRM" => "strm",
        b"SSEQ" => "sseq",
        b"SSAR" => "ssar",
        b"SBNK" => "sbnk",
        b"SMDH" => "smdh",
        b"CGFX" => "cgfx",
        b"CBMD" => "cbmd",
        b"CFNT" => "bcfnt",
        b"CLYT" => "bclyt",
        b"CLAN" => "bclan",
        b"CWAV" => "bcwav",
        b"CSTM" => "bcstm",
        b"MsgS" => "msbt",
        b"IVFC" => "romfs",
        b"Yaz0" => "yaz0",
        [b'B', b'C', b'H', 0] => "bch",
        _ => "",
    };
    if !by_magic.is_empty() {
        return by_magic;
    }
    if probe::<Ncch<Blob>>(data) {
        return "ncch";
    }
    if probe::<Exefs<Blob>>(data) {
        return "exefs";
    }
    if data.size() >= 0x28 && probe::<Bclim<Blob>>(data) {
        return "bclim";
    }
    "data"
}

/// The compression that a file seems to have, or nothing.
fn scheme(data: &Blob, blz: bool) -> &'static str {
    if !(4..=LARGEST).contains(&data.size()) {
        return "";
    }
    let first = data.u32_at(0).unwrap_or(0);
    match first & 0xFF {
        _ if blz => "BLZ",
        // A header that gives no size is almost never one.
        _ if first >> 8 == 0 => "",
        0x10 => "LZ10",
        0x11 => "LZ11",
        0x24 | 0x28 => "Huffman",
        0x30 => "RLE",
        _ if first == u32::from_le_bytes(*b"Yaz0") => "Yaz0",
        _ => "",
    }
}

/// Decompresses a file if it is compressed.
fn unpack(data: Blob, blz: bool) -> File {
    let size = data.size();
    let plain = |data: Blob| File {
        kind: kind(&data, false),
        data,
        packed: None,
    };
    let scheme = scheme(&data, blz);
    if scheme.is_empty() {
        return plain(data);
    }
    let out = data.read_all().and_then(|packed| match scheme {
        "BLZ" => blz::decompress(&packed),
        "Yaz0" => cartnip::yaz0::decompress(&packed),
        _ => {
            // Many files only start like a compressed one: what comes out has to account for the file.
            let info = cx::measure(&packed)?;
            if (info.compressed_size as u64) + 32 < size {
                return Err(Error::Invalid("more follows"));
            }
            cx::decompress(&packed)
        }
    });
    match out {
        Ok(out) => File {
            packed: Some((scheme, size)),
            ..plain(blob(out))
        },
        Err(_) => plain(data),
    }
}

impl Rom {
    pub fn new(source: impl Source + 'static) -> Self {
        Rom {
            data: View::new(Rc::new(source)),
            unpacked: RefCell::default(),
        }
    }

    /// The file at a path. The ROM itself is at the empty one.
    pub fn open(&self, path: &str) -> Result<File> {
        if path.is_empty() {
            let data = self.data.clone();
            return Ok(File {
                kind: kind(&data, true),
                data,
                packed: None,
            });
        }
        let kept = self
            .unpacked
            .borrow()
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, f)| f.clone());
        if let Some(file) = kept {
            return Ok(file);
        }
        let (parent, key) = path.rsplit_once('/').unwrap_or(("", path));
        let (data, blz) = child(&self.open(parent)?, key)?;
        let file = unpack(data, blz);
        if file.packed.is_some() {
            let mut unpacked = self.unpacked.borrow_mut();
            if unpacked.len() == KEPT {
                unpacked.remove(0);
            }
            unpacked.push((path.to_owned(), file.clone()));
        }
        Ok(file)
    }

    /// The files in the one at a path, as JSON.
    pub fn list(&self, path: &str) -> Result<String> {
        let mut left = LOOKED_AT;
        let items = children(&self.open(path)?)?.into_iter().map(|c| {
            let size = c.data.size();
            let scheme = scheme(&c.data, c.blz);
            let (kind, packed) = if scheme.is_empty() {
                (kind(&c.data, false), "")
            } else if size > left {
                ("", scheme)
            } else {
                left -= size;
                let file = unpack(c.data, c.blz);
                (file.kind, file.packed.map_or("", |p| p.0))
            };
            format!(
                "{{\"key\":{},\"name\":{},\"size\":{size},\"kind\":\"{kind}\",\"packed\":\"{packed}\",\"holds\":{}}}",
                json::string(&c.key),
                json::string(&c.name),
                holds_files(kind)
            )
        });
        Ok(json::array(items))
    }
}

pub fn holds_files(kind: &str) -> bool {
    matches!(
        kind,
        "nds"
            | "gba"
            | "ncsd"
            | "ncch"
            | "cia"
            | "narc"
            | "sdat"
            | "garc"
            | "darc"
            | "sarc"
            | "exefs"
            | "romfs"
    )
}

const SOUNDS: [(Sound, &str); 5] = [
    (Sound::Sequence, "sequences"),
    (Sound::SequenceArchive, "sequence archives"),
    (Sound::Bank, "banks"),
    (Sound::WaveArchive, "wave archives"),
    (Sound::Stream, "streams"),
];

fn parse<T: std::str::FromStr>(key: &str) -> Result<T> {
    key.parse().map_err(|_| Error::Invalid("no such file"))
}

const NO_FILE: Error = Error::Invalid("no such file");

/// One file of a container, without listing the others. The flag says that it is BLZ.
fn child(file: &File, key: &str) -> Result<(Blob, bool)> {
    let data = file.data.clone();
    let whole = match file.kind {
        "nds" => {
            let rom = data.as_nds()?;
            match key {
                "arm9" => rom.program(Cpu::Arm9)?,
                "arm7" => rom.program(Cpu::Arm7)?,
                _ => {
                    let id: u16 = parse(key)?;
                    let blz = overlays(&rom)?.get(&id).is_some_and(|o| o.1);
                    return Ok((rom.file(id)?, blz));
                }
            }
        }
        "gba" => {
            let at: u64 = parse(key)?;
            let rest = data.slice_from(at)?;
            // The end is known only after decoding. What does not shrink can be larger than what comes out.
            let size = (rest.u32_at(0)? >> 8) as u64;
            let most = rest.slice(0, (size * 2 + 1024).min(rest.size()))?;
            let info =
                cx::measure(&most.read_all()?).or_else(|_| cx::measure(&rest.read_all()?))?;
            rest.slice(0, info.compressed_size as u64)?
        }
        "narc" => data.as_narc()?.file(parse(key)?)?,
        "garc" => {
            let (entry, slot) = key.split_once('.').ok_or(NO_FILE)?;
            let entry = data.as_garc()?.entry(parse(entry)?)?;
            entry.get(parse(slot)?)?.ok_or(NO_FILE)?
        }
        "sdat" => {
            let (kind, index) = key.split_once('.').ok_or(NO_FILE)?;
            let (kind, _) = SOUNDS.get(parse::<usize>(kind)?).ok_or(NO_FILE)?;
            data.as_sdat()?
                .entry(*kind, parse(index)?)?
                .ok_or(NO_FILE)?
        }
        "sarc" => {
            let sarc = data.as_sarc()?;
            sarc.data(&sarc.node(parse(key)?)?)?
        }
        "ncsd" => data.as_ncsd()?.partition(parse(key)?)?.ok_or(NO_FILE)?,
        _ => {
            let all = children(file)?;
            all.into_iter().find(|c| c.key == key).ok_or(NO_FILE)?.data
        }
    };
    Ok((whole, false))
}

/// The name of every overlay and whether it is compressed, by its file.
fn overlays(rom: &Nds<Blob>) -> Result<BTreeMap<u16, (String, bool)>> {
    let mut out = BTreeMap::new();
    for (cpu, name) in [(Cpu::Arm9, "arm9"), (Cpu::Arm7, "arm7")] {
        for o in rom.overlays(cpu)? {
            let o = o?;
            out.insert(
                o.file_id,
                (
                    format!("programs/{name} overlays/{:03}", o.id),
                    o.compressed,
                ),
            );
        }
    }
    Ok(out)
}

fn children(file: &File) -> Result<Vec<Child>> {
    let data = file.data.clone();
    let mut out = Vec::new();
    let mut add = |key: String, name: String, data: Blob| {
        out.push(Child {
            key,
            name,
            data,
            blz: false,
        })
    };
    match file.kind {
        "nds" => {
            let rom = data.as_nds()?;
            add(
                "arm9".into(),
                "programs/arm9".into(),
                rom.program(Cpu::Arm9)?,
            );
            add(
                "arm7".into(),
                "programs/arm7".into(),
                rom.program(Cpu::Arm7)?,
            );
            let (overlays, mut names) = (overlays(&rom)?, BTreeMap::new());
            for (path, id) in rom.names()?.files()? {
                names.insert(id, path);
            }
            for id in 0..rom.file_count() as u16 {
                let overlay = overlays.get(&id);
                let name = names.remove(&id).or_else(|| Some(overlay?.0.clone()));
                out.push(Child {
                    key: id.to_string(),
                    name: name.unwrap_or_else(|| format!("unnamed/{id:04}")),
                    data: rom.file(id)?,
                    blz: overlay.is_some_and(|o| o.1),
                });
            }
        }
        "gba" => {
            for (at, info) in data.clone().as_gba()?.find_compressed(128)? {
                let block = data.slice(at, info.compressed_size as u64)?;
                add(
                    at.to_string(),
                    format!("compressed data/{:08X}", 0x0800_0000 + at),
                    block,
                );
            }
        }
        "narc" => {
            let narc = data.as_narc()?;
            let mut names: BTreeMap<_, _> = narc
                .names()?
                .files()?
                .into_iter()
                .map(|(name, id)| (usize::from(id), name))
                .collect();
            for (i, file) in narc.files().enumerate() {
                let name = names.remove(&i).unwrap_or_else(|| format!("{i:04}"));
                add(i.to_string(), name, file?);
            }
        }
        "garc" => {
            let garc = data.as_garc()?;
            for i in 0..garc.len() {
                let files = garc.entry(i)?.files().collect::<Result<Vec<_>>>()?;
                let one = files.len() == 1;
                for (slot, file) in files {
                    let name = if one {
                        format!("{i:04}")
                    } else {
                        format!("{i:04}/{slot}")
                    };
                    add(format!("{i}.{slot}"), name, file);
                }
            }
        }
        "sdat" => {
            let sdat = data.as_sdat()?;
            for (k, (kind, folder)) in SOUNDS.into_iter().enumerate() {
                for i in 0..sdat.len(kind)? {
                    if let Some(file) = sdat.entry(kind, i)? {
                        let name = match sdat.name(kind, i)? {
                            Some(name) => cartnip::sdat::name_to_string(&name)?,
                            None => format!("{i:04}"),
                        };
                        add(format!("{k}.{i}"), format!("{folder}/{name}"), file);
                    }
                }
            }
        }
        "sarc" => {
            let sarc = data.as_sarc()?;
            for i in 0..sarc.len() {
                let node = sarc.node(i)?;
                let name = match sarc.name(&node)? {
                    Some(name) => String::from_utf8_lossy(&name.read_all()?).into_owned(),
                    None => format!("{:08x}", node.hash),
                };
                add(i.to_string(), name, sarc.data(&node)?);
            }
        }
        "darc" => {
            for (i, (name, file)) in data.as_darc()?.files()?.into_iter().enumerate() {
                add(i.to_string(), name, file);
            }
        }
        "exefs" => {
            let exefs = data.as_exefs()?;
            for (i, entry) in exefs.entries().enumerate() {
                let name = String::from_utf8_lossy(entry.name()).into_owned();
                add(i.to_string(), name, exefs.data(&entry)?);
            }
        }
        "romfs" => {
            let romfs = data.as_ctr_romfs()?;
            let mut files = Vec::new();
            walk(&romfs, romfs.root(), "", &mut files)?;
            for (i, (name, file)) in files.into_iter().enumerate() {
                add(i.to_string(), name, file);
            }
        }
        "ncsd" => {
            let card = data.as_ncsd()?;
            for i in 0..8 {
                if let Some(partition) = card.partition(i)? {
                    let name = match i {
                        0 => "game".into(),
                        1 => "manual".into(),
                        2 => "download play".into(),
                        6 => "update data (New 3DS)".into(),
                        7 => "update data".into(),
                        _ => format!("partition {i}"),
                    };
                    add(i.to_string(), name, partition);
                }
            }
        }
        "ncch" => {
            let ncch = data.as_ncch()?;
            for (name, region) in [
                ("exefs", ncch.exefs()?),
                ("romfs", ncch.romfs()?),
                ("extended header", ncch.extended_header()?),
                ("logo", ncch.logo()?),
                ("plain region", ncch.plain_region()?),
            ] {
                if let Some(region) = region {
                    add(name.into(), name.into(), region);
                }
            }
        }
        "cia" => {
            let cia = data.as_cia()?;
            add("ticket".into(), "ticket".into(), cia.ticket()?);
            add("tmd".into(), "title metadata".into(), cia.tmd()?);
            for content in cia.contents()? {
                let content = content?;
                let note = if content.encrypted {
                    " (encrypted)"
                } else {
                    ""
                };
                add(
                    content.index.to_string(),
                    format!("content {}{note}", content.index),
                    content.data,
                );
            }
        }
        _ => {}
    }
    Ok(out)
}

fn walk(romfs: &CtrRomfs<Blob>, dir: Dir, path: &str, out: &mut Vec<(String, Blob)>) -> Result<()> {
    for file in romfs.files(dir)? {
        out.push((
            format!("{path}{}", romfs.file_name(file)?),
            romfs.data(file)?,
        ));
    }
    for dir in romfs.dirs(dir)? {
        walk(romfs, dir, &format!("{path}{}/", romfs.dir_name(dir)?), out)?;
    }
    Ok(())
}
