//! NSBTX, the textures of DS models.
//!
//! [`Nsbtx`] is the file; the textures themselves are in a [`Tex0`] block, which NSBMD models
//! can also contain. Textures and palettes are separate lists. The models that use them say
//! which go together; without a model, [`Tex0::guess_palette`] goes by their names.
#![no_std]

extern crate alloc;

use alloc::{vec, vec::Vec};
use cartnip_bgr555::Bgr555;
use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};
pub use cartnip_nitro3d::Name;
use cartnip_nitro3d::{Dictionary, Nitro3d};

/// A texture file.
#[derive(Debug, Clone, Copy)]
pub struct Nsbtx<B> {
    textures: Tex0<B>,
}

impl<B: Bytes> Format<B> for Nsbtx<B> {
    fn parse(src: B) -> Result<Self> {
        let block = Nitro3d::open(src, b"BTX0")?.find(b"TEX0")?;
        let block = block.ok_or(Error::Invalid("NSBTX has no TEX0 block"))?;
        Ok(Nsbtx {
            textures: block.parse_as()?,
        })
    }
}

impl<B: Bytes> Probe<B> for Nsbtx<B> {
    fn probe(src: &B) -> Confidence {
        match Nsbtx::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(_) => Confidence::No,
        }
    }
}

impl<B: Bytes> Nsbtx<B> {
    /// The textures and palettes.
    pub fn textures(&self) -> &Tex0<B> {
        &self.textures
    }
}

/// How a texture stores its pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextureFormat {
    /// 5-bit palette index, 3-bit alpha.
    A3I5 = 1,
    /// 2-bit palette index.
    Palette4 = 2,
    /// 4-bit palette index.
    Palette16 = 3,
    /// 8-bit palette index.
    Palette256 = 4,
    /// 4x4 blocks that each use their own part of the palette.
    Compressed = 5,
    /// 3-bit palette index, 5-bit alpha.
    A5I3 = 6,
    /// BGR555 colours with 1-bit alpha. The only format without a palette.
    Direct = 7,
}

/// A texture's description.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Texture {
    /// Its name.
    pub name: Name,
    /// How its pixels are stored.
    pub format: TextureFormat,
    /// Width in pixels.
    pub width: u16,
    /// Height in pixels.
    pub height: u16,
    /// Whether palette index 0 is transparent instead of a colour.
    pub transparent_zero: bool,
    offset: u32,
}

/// A palette's description.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Its name.
    pub name: Name,
    offset: u32,
}

/// A list of textures and a list of palettes.
#[derive(Debug, Clone, Copy)]
pub struct Tex0<B> {
    block: B,
    textures: Dictionary<B>,
    palettes: Dictionary<B>,
    texels: u32,
    compressed: u32,
    compressed_info: u32,
    colors: B,
}

impl<B: Bytes> Format<B> for Tex0<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"TEX0")?;
        let head: [u8; 0x3C] = src.array_at(0)?;
        let colors = src.slice_from(le::u32(&head, 0x38).into())?;
        let colors_len = u64::from(le::u16(&head, 0x30)) * 8;
        Ok(Tex0 {
            textures: Dictionary::new(&src, le::u16(&head, 0x0E).into())?,
            palettes: Dictionary::new(&src, le::u32(&head, 0x34).into())?,
            texels: le::u32(&head, 0x14),
            compressed: le::u32(&head, 0x24),
            compressed_info: le::u32(&head, 0x28),
            colors: colors.slice(0, colors_len.min(colors.size()))?,
            block: src,
        })
    }
}

impl<B: Bytes> Tex0<B> {
    /// Number of textures.
    pub fn len(&self) -> usize {
        self.textures.len()
    }

    /// Whether there are no textures.
    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }

    /// A texture by index.
    pub fn texture(&self, index: usize) -> Result<Texture> {
        // The GPU register the DS loads for this texture.
        let bits = self.textures.get(index)?.u32_at(0)?;
        let format = match bits >> 26 & 7 {
            1 => TextureFormat::A3I5,
            2 => TextureFormat::Palette4,
            3 => TextureFormat::Palette16,
            4 => TextureFormat::Palette256,
            5 => TextureFormat::Compressed,
            6 => TextureFormat::A5I3,
            7 => TextureFormat::Direct,
            _ => return Err(Error::Unsupported("texture without a format")),
        };
        Ok(Texture {
            name: self.textures.name(index)?,
            format,
            width: 8 << (bits >> 20 & 7),
            height: 8 << (bits >> 23 & 7),
            transparent_zero: bits >> 29 & 1 != 0,
            offset: (bits & 0xFFFF) * 8,
        })
    }

    /// Every texture.
    pub fn textures(&self) -> impl ExactSizeIterator<Item = Result<Texture>> + '_ {
        (0..self.len()).map(|i| self.texture(i))
    }

    /// A texture by name.
    pub fn find_texture(&self, name: &[u8]) -> Result<Option<Texture>> {
        self.textures
            .find(name)?
            .map(|i| self.texture(i))
            .transpose()
    }

    /// Every palette.
    pub fn palettes(&self) -> impl ExactSizeIterator<Item = Result<Palette>> + '_ {
        (0..self.palettes.len()).map(|i| self.palette(i))
    }

    fn palette(&self, index: usize) -> Result<Palette> {
        let offset = u32::from(self.palettes.get(index)?.u16_at(0)?) * 8;
        Ok(Palette {
            name: self.palettes.name(index)?,
            offset,
        })
    }

    /// A palette by name.
    pub fn find_palette(&self, name: &[u8]) -> Result<Option<Palette>> {
        self.palettes
            .find(name)?
            .map(|i| self.palette(i))
            .transpose()
    }

    /// The palette that most likely belongs to `texture`, going by their names.
    ///
    /// Palettes are usually named after their texture, often with `_pl` added. Frames of an
    /// animation (`boy.1`, `boy.2`) share the one without the number. Failing all that, the name
    /// with the longest run of characters in common wins.
    pub fn guess_palette(&self, texture: &Texture) -> Result<Option<Palette>> {
        let name = texture.name.as_bytes();
        let stem = match name.iter().rposition(|&b| b == b'.') {
            Some(dot) => &name[..dot],
            None => name,
        };
        for wanted in [name, stem] {
            for suffix in [&b""[..], b"_pl"] {
                for index in 0..self.palettes.len() {
                    if self.palettes.name(index)?.as_bytes().strip_suffix(suffix) == Some(wanted) {
                        return self.palette(index).map(Some);
                    }
                }
            }
        }
        let mut best = None;
        for index in 0..self.palettes.len() {
            let score = similarity(stem, self.palettes.name(index)?.as_bytes());
            if best.map_or(true, |(top, _)| score > top) {
                best = Some((score, index));
            }
        }
        best.map(|(_, index)| self.palette(index)).transpose()
    }

    /// Decodes a texture to RGBA, 8 bits per channel, top row first.
    ///
    /// Every format but [`TextureFormat::Direct`] needs a palette. Colours the palette does not
    /// have come out transparent.
    pub fn decode(&self, texture: &Texture, palette: Option<&Palette>) -> Result<Vec<u8>> {
        let count = usize::from(texture.width) * usize::from(texture.height);
        let (indices_size, alpha_bits) = match texture.format {
            TextureFormat::Palette4 => (count / 4, 0),
            TextureFormat::Palette16 => (count / 2, 0),
            TextureFormat::Palette256 => (count, 0),
            TextureFormat::A3I5 => (count, 3),
            TextureFormat::A5I3 => (count, 5),
            TextureFormat::Direct => return self.decode_direct(texture, count),
            TextureFormat::Compressed => {
                return self.decode_compressed(texture, &self.palette_data(palette)?)
            }
        };
        let start = u64::from(self.texels) + u64::from(texture.offset);
        let data = self.block.bytes_at(start, indices_size as u64)?;
        let colors = self.palette_data(palette)?;
        let colors = colors.read_all()?;
        // One output pixel for every value a stored pixel can have.
        let mut table = [[0u8; 4]; 256];
        let index_bits = match texture.format {
            TextureFormat::Palette4 => 2,
            TextureFormat::Palette16 => 4,
            _ => 8 - alpha_bits,
        };
        for (value, out) in table.iter_mut().enumerate() {
            let index = value & ((1 << index_bits) - 1);
            let Some(color) = colors.get(index * 2..index * 2 + 2) else {
                continue;
            };
            let [r, g, b] = Bgr555(le::u16(color, 0)).to_rgb8();
            let alpha = match alpha_bits {
                0 if index == 0 && texture.transparent_zero => continue,
                0 => 255,
                bits => ((value >> index_bits) * 255 / ((1 << bits) - 1)) as u8,
            };
            *out = [r, g, b, alpha];
        }
        let mut out = Vec::with_capacity(count * 4);
        let per_byte = if alpha_bits == 0 { 8 / index_bits } else { 1 };
        for &byte in data.iter() {
            for i in 0..per_byte {
                let value = if per_byte == 1 {
                    byte
                } else {
                    byte >> (i * index_bits) & ((1 << index_bits) - 1)
                };
                out.extend_from_slice(&table[usize::from(value)]);
            }
        }
        Ok(out)
    }

    fn palette_data(&self, palette: Option<&Palette>) -> Result<B> {
        let palette = palette.ok_or(Error::Invalid("this texture needs a palette"))?;
        let offset = u64::from(palette.offset);
        if offset >= self.colors.size() {
            return Err(Error::Invalid("palette lies outside the colour data"));
        }
        self.colors.slice_from(offset)
    }

    fn decode_direct(&self, texture: &Texture, count: usize) -> Result<Vec<u8>> {
        let start = u64::from(self.texels) + u64::from(texture.offset);
        let data = self.block.bytes_at(start, count as u64 * 2)?;
        let mut out = Vec::with_capacity(count * 4);
        for pixel in data.chunks_exact(2) {
            let color = le::u16(pixel, 0);
            out.extend_from_slice(&if color >> 15 != 0 {
                opaque(color)
            } else {
                [0; 4]
            });
        }
        Ok(out)
    }

    /// Each 4x4 block has 2 bits per pixel, a row per byte. A 16-bit word stored elsewhere says
    /// where its colours are and whether the last ones are mixed from the first two.
    fn decode_compressed(&self, texture: &Texture, palette: &B) -> Result<Vec<u8>> {
        let (width, height) = (usize::from(texture.width), usize::from(texture.height));
        let blocks = (width * height / 16) as u64;
        let offset = u64::from(texture.offset);
        let texels = self
            .block
            .bytes_at(u64::from(self.compressed) + offset, blocks * 4)?;
        let info = u64::from(self.compressed_info) + offset / 2;
        let info = self.block.bytes_at(info, blocks * 2)?;
        let palette = palette.read_all()?;
        let mut out = vec![0; width * height * 4];
        for (i, (rows, info)) in texels.chunks_exact(4).zip(info.chunks_exact(2)).enumerate() {
            let info = le::u16(info, 0);
            let base = usize::from(info & 0x3FFF) * 4;
            let color = |n: usize| {
                palette
                    .get(base + n * 2..base + n * 2 + 2)
                    .map(|c| le::u16(c, 0))
            };
            let solid = |n: usize| color(n).map_or([0; 4], opaque);
            let colors = match (info >> 14, color(0), color(1)) {
                (0, ..) => [solid(0), solid(1), solid(2), [0; 4]],
                (1, Some(a), Some(b)) => [opaque(a), opaque(b), opaque(mix(a, b, 1, 1)), [0; 4]],
                (2, ..) => [solid(0), solid(1), solid(2), solid(3)],
                (3, Some(a), Some(b)) => [
                    opaque(a),
                    opaque(b),
                    opaque(mix(a, b, 5, 3)),
                    opaque(mix(a, b, 3, 5)),
                ],
                _ => [[0; 4]; 4],
            };
            let (x, y) = (i % (width / 4) * 4, i / (width / 4) * 4);
            for (dy, &row) in rows.iter().enumerate() {
                let start = ((y + dy) * width + x) * 4;
                for (dx, pixel) in out[start..start + 16].chunks_exact_mut(4).enumerate() {
                    pixel.copy_from_slice(&colors[usize::from(row >> (dx * 2) & 3)]);
                }
            }
        }
        Ok(out)
    }
}

fn opaque(color: u16) -> [u8; 4] {
    let [r, g, b] = Bgr555(color).to_rgb8();
    [r, g, b, 255]
}

/// Mixes two colours before they are expanded to 8 bits, as the GPU does.
fn mix(a: u16, b: u16, weight_a: u16, weight_b: u16) -> u16 {
    [0, 5, 10].into_iter().fold(0, |out, shift| {
        let sum = (a >> shift & 31) * weight_a + (b >> shift & 31) * weight_b;
        out | (sum / (weight_a + weight_b)) << shift
    })
}

/// The longest run two names share, then how long they start the same.
fn similarity(a: &[u8], b: &[u8]) -> (usize, usize) {
    let common = |a: &[u8], b: &[u8]| a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let runs = (0..a.len()).flat_map(|i| (0..b.len()).map(move |j| (i, j)));
    let longest = runs.map(|(i, j)| common(&a[i..], &b[j..])).max();
    (longest.unwrap_or(0), common(a, b))
}

/// Adds [`as_nsbtx`](NsbtxExt::as_nsbtx) to any bytes.
pub trait NsbtxExt: Bytes {
    /// Interprets these bytes as a texture file.
    #[allow(clippy::wrong_self_convention)]
    fn as_nsbtx(self) -> Result<Nsbtx<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> NsbtxExt for B {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similarity_prefers_long_runs_then_common_starts() {
        assert!(similarity(b"ngrass", b"grass") > similarity(b"ngrass", b"ngr"));
        assert!(similarity(b"asphalt", b"asphalt1") > similarity(b"asphalt", b"xasphalt"));
    }

    #[test]
    fn colors_are_mixed_at_five_bits() {
        assert_eq!(mix(0x001F, 0x7C00, 1, 1), 0x3C0F);
        assert_eq!(mix(0x001F, 0, 5, 3), 19);
    }
}
