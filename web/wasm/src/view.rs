//! What a file looks and sounds like.

use crate::{
    json,
    tree::{holds_files, Rom},
    Blob,
};
use cartnip::{
    bclim::BclimExt,
    bgr555::Palette,
    core::{Bytes, Error, Result, Source},
    gb::GbExt,
    gba::GbaExt,
    gba_save,
    msbt::{MsbtExt, Part},
    ncch::NcchExt,
    ncgr::NcgrExt,
    nclr::NclrExt,
    ncsd::NcsdExt,
    nds::{Cpu, Language, NdsExt},
    nsbtx::NsbtxExt,
    planar::Planar,
    smdh::{self, SmdhExt},
    strm::StrmExt,
    swar::SwarExt,
    tiles::{Depth, IndexedImage, Tiles},
};

const NOTHING: Error = Error::Invalid("there is nothing to show");

/// What is known of a file, as JSON: its fields, and how many pictures and sounds it has.
pub fn info(rom: &Rom, path: &str) -> Result<String> {
    let file = rom.open(path)?;
    let mut fields = Vec::new();
    let (mut images, mut sounds) = (Vec::new(), 0);
    // A damaged file still has a size and bytes to show.
    let problem = describe(&file.data, file.kind, &mut fields, &mut images, &mut sounds).err();
    if file.packed.is_some()
        && file.kind == "data"
        && path_is_gba(rom, path)
        && file.data.size() % 32 == 0
    {
        images.push("as 4-bit tiles".into());
    }
    let fields = fields
        .into_iter()
        .map(|(name, value)| json::array([json::string(name), json::string(&value)]));
    let (packed, packed_size) = file.packed.unwrap_or(("", 0));
    Ok(format!(
        "{{\"kind\":\"{}\",\"holds\":{},\"size\":{},\"packed\":\"{packed}\",\"packedSize\":{packed_size},\"fields\":{},\
         \"images\":{},\"sounds\":{sounds},\"text\":{},\"problem\":{}}}",
        file.kind,
        holds_files(file.kind),
        file.data.size(),
        json::array(fields),
        json::array(images.iter().map(|i| json::string(i))),
        file.kind == "msbt",
        problem.map_or("null".into(), |e| json::string(&e.to_string())),
    ))
}

fn path_is_gba(rom: &Rom, path: &str) -> bool {
    !path.contains('/') && rom.open("").is_ok_and(|f| f.kind == "gba")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn yes(value: bool) -> String {
    if value { "yes" } else { "no" }.into()
}

fn checksum(matches: bool) -> String {
    if matches { "correct" } else { "wrong" }.into()
}

type Fields = Vec<(&'static str, String)>;

fn describe(
    data: &Blob,
    kind: &str,
    fields: &mut Fields,
    images: &mut Vec<String>,
    sounds: &mut usize,
) -> Result<()> {
    let data = data.clone();
    match kind {
        "nds" => {
            let rom = data.as_nds()?;
            let h = rom.header();
            if let Some(banner) = rom.banner()? {
                let title: String = banner.title(Language::English)?.ok_or(NOTHING)?.collect();
                fields.push(("Name", title));
                images.push("icon".into());
            }
            fields.push(("Title", text(h.title())));
            fields.push(("Game code", text(&h.game_code())));
            fields.push(("Maker", text(&h.maker_code())));
            fields.push(("Revision", h.version().to_string()));
            let console = match h.unit_code() {
                0 => "DS",
                2 => "DS, with extras on a DSi",
                3 => "DSi only",
                _ => "unknown",
            };
            fields.push(("Console", console.into()));
            fields.push(("Files", rom.file_count().to_string()));
            fields.push(("Overlays", rom.overlays(Cpu::Arm9)?.count().to_string()));
            fields.push((
                "Header checksum",
                checksum(h.checksum() == h.expected_checksum()),
            ));
        }
        "gba" => {
            let rom = data.clone().as_gba()?;
            let h = rom.header();
            fields.push(("Title", text(h.title())));
            fields.push(("Game code", text(&h.game_code())));
            fields.push(("Maker", text(&h.maker_code())));
            fields.push(("Revision", h.version().to_string()));
            let bytes = data.read_all()?;
            let save = gba_save::detect(&bytes)
                .map(|l| format!("{} (version {})", l.kind.library(), l.version));
            fields.push(("Save memory", save.unwrap_or_else(|| "none found".into())));
            fields.push(("Clock", yes(gba_save::has_rtc(&bytes))));
            fields.push((
                "Header checksum",
                checksum(h.checksum() == h.expected_checksum()),
            ));
        }
        "gb" => {
            let rom = data.clone().as_gb()?;
            let h = rom.header();
            fields.push(("Title", text(h.title())));
            fields.push(("Color", format!("{:?}", h.cgb_support())));
            fields.push(("Super Game Boy", yes(h.supports_sgb())));
            if let Some(t) = h.cartridge_type() {
                fields.push(("Mapper", format!("{:?}", t.mapper)));
                fields.push(("Battery", yes(t.battery)));
                fields.push(("Clock", yes(t.timer)));
            }
            fields.push((
                "Save RAM",
                h.ram_size()
                    .map_or("unknown".into(), |s| format!("{} KiB", s >> 10)),
            ));
            fields.push((
                "Header checksum",
                checksum(h.checksum() == h.expected_checksum()),
            ));
            fields.push((
                "ROM checksum",
                checksum(h.global_checksum() == rom.expected_global_checksum()?),
            ));
            images.extend((0..data.size() >> 14).map(|bank| format!("bank {bank}")));
        }
        "ncsd" => {
            let card = data.as_ncsd()?;
            fields.push(("Media id", format!("{:016X}", card.media_id())));
            if let Some(game) = card.partition(0)? {
                describe(&game, "ncch", fields, images, sounds)?;
            }
        }
        "ncch" => {
            use cartnip::exefs::ExefsExt;
            let ncch = data.as_ncch()?;
            if let (Some(exefs), false) = (ncch.exefs()?, ncch.is_marked_encrypted()) {
                if let Some(icon) = exefs.as_exefs()?.file("icon")? {
                    describe(&icon, "smdh", fields, images, sounds)?;
                }
            }
            fields.push(("Product code", text(ncch.product_code())));
            fields.push(("Program id", format!("{:016X}", ncch.program_id())));
            fields.push(("Encrypted", yes(ncch.is_marked_encrypted())));
        }
        "smdh" => {
            let title = data.as_smdh()?.title(smdh::Language::English)?;
            fields.push(("Name", title.long));
            fields.push(("Publisher", title.publisher));
            images.push("icon".into());
        }
        "ncgr" => {
            let g = data.as_ncgr()?;
            fields.push(("Tiles", g.tiles().len().to_string()));
            fields.push(("Colours", g.depth().colors().to_string()));
            images.push("tiles".into());
        }
        "nclr" => {
            fields.push(("Colours", data.as_nclr()?.colors().len().to_string()));
            images.push("palette".into());
        }
        "bclim" => {
            let image = data.as_bclim()?;
            fields.push(("Size", format!("{} × {}", image.width(), image.height())));
            fields.push(("Format", format!("{:?}", image.format())));
            images.push("image".into());
        }
        "nsbtx" => {
            let file = data.as_nsbtx()?;
            for t in file.textures().textures() {
                let t = t?;
                images.push(format!(
                    "{} ({} × {})",
                    text(t.name.as_bytes()),
                    t.width,
                    t.height
                ));
            }
            fields.push(("Textures", images.len().to_string()));
        }
        "swar" => {
            *sounds = data.as_swar()?.len();
            fields.push(("Samples", sounds.to_string()));
        }
        "strm" => {
            let s = data.as_strm()?;
            fields.push(("Channels", s.channels().to_string()));
            fields.push(("Rate", format!("{} Hz", s.sample_rate())));
            *sounds = 1;
        }
        "msbt" => {
            let messages = data.as_msbt()?.messages()?;
            fields.push(("Messages", messages.map_or(0, |m| m.len()).to_string()));
        }
        _ => {}
    }
    Ok(())
}

/// A width and a height as 32-bit numbers, and the pixels as red, green, blue and alpha.
fn picture(width: usize, height: usize, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() + 8);
    out.extend_from_slice(&(width as u32).to_le_bytes());
    out.extend_from_slice(&(height as u32).to_le_bytes());
    out.extend_from_slice(rgba);
    out
}

/// Shades of grey in place of a palette, from dark to light.
fn greys(count: usize) -> Vec<u8> {
    (0..count)
        .flat_map(|i| {
            let level = (i * 31 / (count - 1)) as u16;
            (level | level << 5 | level << 10).to_le_bytes()
        })
        .collect()
}

fn indexed(image: &IndexedImage, palette: &[u8]) -> Result<Vec<u8>> {
    Ok(picture(
        image.width,
        image.height,
        &image.to_rgba8(&Palette::new(palette))?,
    ))
}

/// Picture `index` of a file. `palette` is the path of an NCLR for those that have no colours.
pub fn image(rom: &Rom, path: &str, index: usize, palette: Option<&str>) -> Result<Vec<u8>> {
    let file = rom.open(path)?;
    let data = file.data;
    match file.kind {
        "nds" => {
            let banner = data.as_nds()?.banner()?.ok_or(NOTHING)?;
            let image = Tiles::new(banner.icon_tiles()?, Depth::Bpp4).to_image(4)?;
            indexed(&image, &banner.icon_palette()?.read_all()?)
        }
        "gb" => {
            let bank = data.slice((index as u64) << 14, 1 << 14)?;
            let image = Planar::game_boy(bank).to_image(32)?;
            // Colour 0 is the lightest.
            let shades = [
                [224, 248, 208],
                [136, 192, 112],
                [52, 104, 86],
                [8, 24, 32u8],
            ];
            let pixels = image.pixels.iter().flat_map(|&p| {
                let [r, g, b] = shades[usize::from(p & 3)];
                [r, g, b, 255]
            });
            Ok(picture(
                image.width,
                image.height,
                &pixels.collect::<Vec<_>>(),
            ))
        }
        "ncsd" => smdh_icon(&icon_of(data.as_ncsd()?.partition(0)?.ok_or(NOTHING)?)?),
        "ncch" => smdh_icon(&icon_of(data)?),
        "smdh" => smdh_icon(&data),
        "ncgr" => {
            let g = data.as_ncgr()?;
            let columns = g.size_in_tiles().map_or(32, |(w, _)| usize::from(w).max(1));
            let image = g.to_image(columns)?;
            let colors = match palette {
                Some(path) => rom
                    .open(path)?
                    .data
                    .as_nclr()?
                    .colors()
                    .into_inner()
                    .read_all()?
                    .into_owned(),
                None => greys(g.depth().colors()),
            };
            indexed(&image, &colors)
        }
        "nclr" => {
            let colors = data.as_nclr()?.colors();
            let count = colors.len();
            let mut rgba: Vec<u8> = colors
                .colors()?
                .flat_map(|c| {
                    let [r, g, b] = c.to_rgb8();
                    [r, g, b, 255]
                })
                .collect();
            let rows = count.div_ceil(16);
            rgba.resize(rows * 64, 0);
            Ok(picture(16, rows, &rgba))
        }
        "bclim" => {
            let image = data.as_bclim()?;
            Ok(picture(
                image.width().into(),
                image.height().into(),
                &image.to_rgba8()?,
            ))
        }
        "nsbtx" => {
            let file = data.as_nsbtx()?;
            let textures = file.textures();
            let texture = textures.texture(index)?;
            let palette = textures.guess_palette(&texture)?;
            let rgba = textures.decode(&texture, palette.as_ref())?;
            Ok(picture(texture.width.into(), texture.height.into(), &rgba))
        }
        "data" if file.packed.is_some() => {
            indexed(&Tiles::new(data, Depth::Bpp4).to_image(16)?, &greys(16))
        }
        _ => Err(NOTHING),
    }
}

fn icon_of(ncch: Blob) -> Result<Blob> {
    use cartnip::exefs::ExefsExt;
    let exefs = ncch.as_ncch()?.exefs()?.ok_or(NOTHING)?;
    exefs.as_exefs()?.file("icon")?.ok_or(NOTHING)
}

fn smdh_icon(data: &Blob) -> Result<Vec<u8>> {
    let pixels = data.clone().as_smdh()?.large_icon()?;
    let rgba: Vec<u8> = pixels
        .into_iter()
        .flat_map(|[r, g, b]| [r, g, b, 255])
        .collect();
    Ok(picture(48, 48, &rgba))
}

/// Sound `index` of a file: the rate and the number of channels as 32-bit numbers, then the samples of
/// each channel in turn as 16-bit ones.
pub fn audio(rom: &Rom, path: &str, index: usize) -> Result<Vec<u8>> {
    let file = rom.open(path)?;
    let (rate, channels) = match file.kind {
        "swar" => {
            let sample = file.data.as_swar()?.get(index)?;
            (sample.sample_rate(), vec![sample.decode()?])
        }
        "strm" => {
            let strm = file.data.as_strm()?;
            let channels = (0..strm.channels())
                .map(|c| strm.decode(c))
                .collect::<Result<Vec<_>>>()?;
            (strm.sample_rate(), channels)
        }
        _ => return Err(NOTHING),
    };
    let mut out = u32::from(rate).to_le_bytes().to_vec();
    out.extend_from_slice(&(channels.len() as u32).to_le_bytes());
    for channel in channels {
        out.extend(channel.iter().flat_map(|s| s.to_le_bytes()));
    }
    Ok(out)
}

/// The messages of a file, as JSON: a label and a text each.
pub fn messages(rom: &Rom, path: &str) -> Result<String> {
    let msbt = rom.open(path)?.data.as_msbt()?;
    let messages = msbt.messages()?.ok_or(NOTHING)?;
    let mut labels = vec![String::new(); messages.len()];
    if let Some(found) = msbt.labels()? {
        for label in found.iter() {
            let label = label?;
            if let Some(slot) = labels.get_mut(label.index as usize) {
                *slot = text(&label.name.read_all()?);
            }
        }
    }
    let mut out = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        let raw = messages.get(i)?;
        let raw = raw.read_all()?;
        let mut line = String::new();
        for part in msbt.parts(&raw) {
            match part? {
                Part::Char('\0') => {}
                Part::Char(c) => line.push(c),
                // A tag, such as a colour or the name of the player.
                _ => line.push('\u{25C6}'),
            }
        }
        out.push(json::array([json::string(label), json::string(&line)]));
    }
    Ok(json::array(out))
}
