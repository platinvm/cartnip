//! What a file looks and sounds like.

use crate::{
    blob, json,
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
    ncer::NcerExt,
    ncgr::{Ncgr, NcgrExt},
    nclr::NclrExt,
    ncsd::NcsdExt,
    nds::{Cpu, Language, NdsExt},
    nsbtx::NsbtxExt,
    nscr::NscrExt,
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
    // Short texts are filled up with zeros.
    String::from_utf8_lossy(bytes)
        .trim_end_matches('\0')
        .to_owned()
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
        "ncer" => {
            let sprites = data.as_ncer()?;
            fields.push(("Sprites", sprites.len().to_string()));
            for i in 0..sprites.len() {
                images.push(format!(
                    "sprite {i}, of {} pieces",
                    sprites.get(i)?.objects().count()
                ));
            }
        }
        "nscr" => {
            let screen = data.as_nscr()?;
            fields.push(("Size", format!("{} × {}", screen.width(), screen.height())));
            images.push("screen".into());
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

/// A width, a height and a flag as 32-bit numbers, and the pixels as red, green, blue and alpha.
fn picture(width: usize, height: usize, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() + 12);
    for number in [width as u32, height as u32, 0] {
        out.extend_from_slice(&number.to_le_bytes());
    }
    out.extend_from_slice(rgba);
    out
}

/// How to show a picture, for those that need more than their own file.
#[derive(Default)]
pub struct Look<'a> {
    /// The path of an NCLR, for the colours.
    pub palette: Option<&'a str>,
    /// The path of an NCGR, for what only says where tiles go.
    pub tiles: Option<&'a str>,
    /// Whether the tiles are in the order of a sprite. Without it, the order that looks right.
    pub sprite: Option<bool>,
    /// Which 16 of the colours, for tiles that have as many.
    pub bank: usize,
}

impl Look<'_> {
    /// The colours from the chosen ones on, or greys.
    fn colors(&self, rom: &Rom, depth: Depth) -> Result<Vec<u8>> {
        let Some(path) = self.palette else {
            // Every bank has the same greys.
            return Ok(greys(depth.colors()).repeat(256 / depth.colors()));
        };
        let all = rom
            .open(path)?
            .data
            .as_nclr()?
            .colors()
            .into_inner()
            .read_all()?
            .into_owned();
        let skip = if depth == Depth::Bpp4 {
            self.bank * 32
        } else {
            0
        };
        Ok(all.get(skip..).unwrap_or_default().to_vec())
    }

    /// The tiles of the chosen NCGR, and the colours for them.
    fn open_tiles(&self, rom: &Rom) -> Result<(Tiles<Blob>, Vec<u8>)> {
        let path = self
            .tiles
            .ok_or(Error::Invalid("it needs the tiles of an NCGR"))?;
        let file = rom.open(path)?.data.as_ncgr()?;
        let tiles = Tiles::new(blob(file.tile_data()?.into_owned()), file.depth());
        Ok((tiles, self.colors(rom, file.depth())?))
    }
}

/// The order of the tiles of a picture that the console draws as several objects, one after another, each at most
/// `largest` tiles wide and high. `None` if the size is not one that is made of whole objects.
fn sprite_order(columns: usize, rows: usize, largest: usize) -> Option<Vec<usize>> {
    let parts = |size: usize| {
        let whole = (0..size / largest).map(|i| (i * largest, largest));
        let rest = size % largest;
        whole
            .chain((rest > 0).then_some((size - rest, rest)))
            .collect::<Vec<_>>()
    };
    if columns % 4 != 0 || rows % 4 != 0 || columns * rows == 0 {
        return None;
    }
    let mut order = Vec::with_capacity(columns * rows);
    for (top, height) in parts(rows) {
        for &(left, width) in &parts(columns) {
            for y in top..top + height {
                order.extend((left..left + width).map(|x| y * columns + x));
            }
        }
    }
    Some(order)
}

/// Puts tile `i` of an image where `order` says.
fn arrange(image: &IndexedImage, order: &[usize]) -> IndexedImage {
    let columns = image.width / 8;
    let mut out = IndexedImage {
        pixels: vec![0; image.pixels.len()],
        ..*image
    };
    for (from, &to) in order.iter().enumerate() {
        for row in 0..8 {
            let at = |tile: usize| (tile / columns * 8 + row) * image.width + tile % columns * 8;
            out.pixels[at(to)..][..8].copy_from_slice(&image.pixels[at(from)..][..8]);
        }
    }
    out
}

/// How many pixels differ from their neighbour in the next tile. Tiles that belong together differ less.
fn seams(image: &IndexedImage) -> usize {
    let at = |x: usize, y: usize| image.pixels[y * image.width + x];
    let upright = (8..image.width)
        .step_by(8)
        .flat_map(|x| (0..image.height).map(move |y| (x, y)));
    let level = (8..image.height)
        .step_by(8)
        .flat_map(|y| (0..image.width).map(move |x| (x, y)));
    upright.filter(|&(x, y)| at(x, y) != at(x - 1, y)).count()
        + level.filter(|&(x, y)| at(x, y) != at(x, y - 1)).count()
}

/// The tiles of an NCGR as a picture, and whether they were put in the order of a sprite.
fn tiles(g: &Ncgr<Blob>, sprite: Option<bool>) -> Result<(IndexedImage, bool)> {
    let columns = g.size_in_tiles().map_or(32, |(w, _)| usize::from(w).max(1));
    let image = g.to_image(columns)?;
    if g.is_linear() || sprite == Some(false) {
        return Ok((image, false));
    }
    let orders = [8, 4]
        .into_iter()
        .filter_map(|n| sprite_order(image.width / 8, image.height / 8, n));
    let best = orders
        .map(|order| arrange(&image, &order))
        .min_by_key(seams);
    let Some(arranged) = best else {
        return Ok((image, false));
    };
    let better = sprite.unwrap_or_else(|| seams(&arranged) * 10 < seams(&image) * 9);
    Ok(if better {
        (arranged, true)
    } else {
        (image, false)
    })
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

/// Picture `index` of a file.
pub fn image(rom: &Rom, path: &str, index: usize, look: &Look) -> Result<Vec<u8>> {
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
            let (image, sprite) = tiles(&g, look.sprite)?;
            let mut out = indexed(&image, &look.colors(rom, g.depth())?)?;
            out[8] = sprite.into();
            Ok(out)
        }
        "ncer" => {
            let (tiles, colors) = look.open_tiles(rom)?;
            let sprites = data.as_ncer()?;
            let (image, _) = sprites.get(index)?.to_image(&tiles, sprites.tile_step())?;
            if image.pixels.is_empty() {
                return Err(NOTHING);
            }
            indexed(&image, &colors)
        }
        "nscr" => {
            let (tiles, colors) = look.open_tiles(rom)?;
            let screen = data.as_nscr()?;
            let (columns, rows) = (
                usize::from(screen.width()) / 8,
                usize::from(screen.height()) / 8,
            );
            // The largest that the console has.
            if columns.max(rows) > 128 {
                return Err(Error::Unsupported("a screen of more than 1024 pixels"));
            }
            let count = (columns * rows).min(screen.len());
            let mut image = IndexedImage {
                width: columns * 8,
                height: rows * 8,
                pixels: vec![0; columns * rows * 64],
            };
            for i in 0..count {
                let entry = screen.get(i)?;
                let Ok(tile) = tiles.get(entry.tile().into()) else {
                    continue;
                };
                let bank = if tiles.depth() == Depth::Bpp4 {
                    entry.palette() << 4
                } else {
                    0
                };
                for (p, &color) in entry
                    .apply(&tile)
                    .iter()
                    .enumerate()
                    .filter(|(_, &color)| color != 0)
                {
                    let (x, y) = (i % columns * 8 + p % 8, i / columns * 8 + p / 8);
                    image.pixels[y * image.width + x] = bank | color;
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sprite_of_96_pixels_is_four_objects() {
        let order = sprite_order(12, 12, 8).unwrap();
        // The first tile of each: 64 x 64, 32 x 64, 64 x 32 and 32 x 32 pixels.
        assert_eq!(
            [order[0], order[64], order[96], order[128]],
            [0, 8, 96, 104]
        );
        let mut all = order.clone();
        all.sort();
        assert!(all.into_iter().eq(0..144));
        assert_eq!(sprite_order(8, 8, 8).unwrap(), (0..64).collect::<Vec<_>>());
        assert_eq!(sprite_order(13, 12, 8), None);
    }

    #[test]
    fn the_order_that_looks_right_is_found() {
        // A disc, once as rows and once cut into objects.
        let pixels = (0..96 * 96)
            .map(|i| u8::from((i % 96 - 48i32).pow(2) + (i / 96 - 48).pow(2) < 1600))
            .collect();
        let whole = IndexedImage {
            width: 96,
            height: 96,
            pixels,
        };
        let order = sprite_order(12, 12, 8).unwrap();
        let mut back = vec![0; 144];
        order
            .iter()
            .enumerate()
            .for_each(|(from, &to)| back[to] = from);
        let cut = arrange(&whole, &back);
        assert_eq!(arrange(&cut, &order), whole);
        assert!(seams(&whole) * 10 < seams(&cut) * 9);
    }
}
