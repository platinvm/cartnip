use crate::dict::{inside, text, Entry};
use crate::{Bch, Section};
use alloc::{string::String, vec::Vec};
use cartnip_core::{le, Bytes, Error, Result};
use cartnip_pica200::TextureFormat;

/// What a texture holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextureKind {
    /// One image.
    Image,
    /// Six images, for a cube map: +x, -x, +y, -y, +z, -z.
    Cube,
    /// No pixel address at all: nothing to decode.
    Empty,
}

/// A texture of a BCH: its size and format, and where its pixels are.
#[derive(Debug, Clone, Copy)]
pub struct Texture<B> {
    src: B,
    strings: Section,
    raw: Section,
    raw_ext: Option<Section>,
    relocation: Section,
    backward: u8,
    object: u64,
    width: u32,
    height: u32,
    mip_levels: u8,
    format: TextureFormat,
    /// Where each face's address is in the commands, counted in words from the start of the
    /// section, and what it is, for the faces that have one.
    faces: [Option<(u64, u32)>; 6],
    face_count: usize,
}

/// The most words in the list of commands of a texture. A real one has about 16.
const MAX_WORDS: u32 = 0x1000;

const DIM: u32 = 0x82;
const ADDR1: u32 = 0x85;

impl<B: Bytes> Texture<B> {
    pub(crate) fn new(bch: &Bch<B>, entry: Entry<B>) -> Result<Self> {
        let object = entry.object_at();
        let head: [u8; 0x20] = bch.src.array_at(object)?;
        let format =
            TextureFormat::from_gpu(head[0x18].into()).ok_or(Error::Invalid("pixel format"))?;
        // The commands of the first texture unit: two words for each, padded to 8 bytes.
        let words = le::u32(&head, 4);
        if words > MAX_WORDS {
            return Err(Error::Invalid("texture commands"));
        }
        let list = inside(&bch.src, bch.commands, le::u32(&head, 0))?;
        let raw = bch.src.bytes_at(list, u64::from(words) * 4)?;
        let (mut height, mut width) = (0, 0);
        let mut faces = [None; 6];
        let mut at = 0;
        while at < raw.len() / 4 {
            let word = |i: usize| -> Result<u32> {
                raw.get(i * 4..i * 4 + 4)
                    .map(|b| le::u32(b, 0))
                    .ok_or(Error::Invalid("texture commands"))
            };
            let (first, command) = (word(at)?, word(at + 1)?);
            let (id, extra, consecutive) = (
                command & 0xFFFF,
                (command >> 20) & 0x7FF,
                command >> 31 != 0,
            );
            // The parameters follow the command word; with `consecutive` each goes to the next register.
            for i in 0..=if consecutive { extra } else { 0 } {
                let index = if i == 0 { at } else { at + 1 + i as usize };
                let value = if i == 0 { first } else { word(index)? };
                match id + i {
                    DIM => {
                        height = value & 0x7FF;
                        width = (value >> 16) & 0x7FF;
                    }
                    reg @ ADDR1..=0x8A => {
                        // The pointer is at this word of the list, counted from the commands.
                        let place = (list - bch.commands.start) / 4 + index as u64;
                        faces[(reg - ADDR1) as usize] = Some((place, value));
                    }
                    _ => {}
                }
            }
            at += 2 + extra as usize;
            // Commands are padded to 8 bytes.
            at += at & 1;
        }
        if width == 0 || height == 0 {
            return Err(Error::Invalid("texture has no pixels"));
        }
        // The first face without an address ends the list, as in SPICA.
        let face_count = faces.iter().take_while(|f| f.is_some()).count();
        if !matches!(face_count, 0 | 1 | 6) {
            return Err(Error::Invalid("texture faces"));
        }
        Ok(Texture {
            src: bch.src.clone(),
            strings: bch.strings,
            raw: bch.raw,
            raw_ext: bch.raw_ext,
            relocation: bch.relocation,
            backward: bch.backward,
            object,
            width,
            height,
            mip_levels: head[0x19],
            format,
            faces,
            face_count,
        })
    }

    /// Its name.
    pub fn name(&self) -> Result<String> {
        let name = self.src.u32_at(self.object + 0x1C)?;
        text(&self.src, inside(&self.src, self.strings, name)?)
    }

    /// Whether this is an image, a cube map, or a texture without a pixel address.
    #[must_use]
    pub fn kind(&self) -> TextureKind {
        match self.face_count {
            0 => TextureKind::Empty,
            6 => TextureKind::Cube,
            _ => TextureKind::Image,
        }
    }

    /// Width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The number of mip levels, counting the full-size image.
    #[must_use]
    pub fn mip_levels(&self) -> u8 {
        self.mip_levels
    }

    /// The pixel format, which is the GPU's own.
    #[must_use]
    pub fn format(&self) -> TextureFormat {
        self.format
    }

    /// The number of images: 1, 6 for a cube map, or 0 if the texture has no address.
    #[must_use]
    pub fn faces(&self) -> usize {
        self.face_count
    }

    /// The stored pixels of the first mip level of one face, as the GPU reads them.
    pub fn data(&self, face: usize) -> Result<B> {
        if face >= self.face_count {
            return Err(Error::Invalid("no such face"));
        }
        let (place, value) = self.faces[face].ok_or(Error::Invalid("no such face"))?;
        let size = self
            .format
            .size_of(self.width as usize, self.height as usize)
            .ok_or(Error::Invalid("texture size"))?;
        let base = self.base_of(place)?;
        let start = base
            .checked_add(u64::from(value))
            .ok_or(Error::Invalid("texture address"))?;
        self.src.slice(start, size as u64)
    }

    /// The section a pointer is relative to, from the relocation table: the pointer is the word
    /// `place` of the commands.
    fn base_of(&self, place: u64) -> Result<u64> {
        let mut at = 0;
        while at < self.relocation.len {
            let chunk = self.src.bytes_at(
                self.relocation.start + at,
                (self.relocation.len - at).min(0x1000),
            )?;
            for entry in chunk.chunks_exact(4).map(|b| le::u32(b, 0)) {
                // Address, target section, source section: 25, 4 and 3 bits.
                let (address, target, source) = (
                    u64::from(entry & 0x1FF_FFFF),
                    (entry >> 25) & 0xF,
                    entry >> 29,
                );
                if source != 2 || address != place {
                    continue;
                }
                // Old versions numbered the sections after the commands differently.
                let target = match self.backward {
                    8..=0x20 if target >= 6 => target - 1,
                    _ => target,
                };
                let section = match target {
                    4..=8 => self.raw,
                    9..=13 => self
                        .raw_ext
                        .ok_or(Error::Invalid("texture address target"))?,
                    _ => return Err(Error::Invalid("texture address target")),
                };
                return Ok(section.start);
            }
            at += chunk.len() as u64;
        }
        Err(Error::Invalid("texture address is not relocated"))
    }

    /// Decodes the first mip level of a face to RGBA, 8 bits per channel, top row first.
    ///
    /// Sizes that are not multiples of 8 are refused, as the GPU does not have them either.
    pub fn to_rgba8(&self, face: usize) -> Result<Vec<u8>> {
        let data = self.data(face)?;
        cartnip_pica200::decode(
            &data.read_all()?,
            self.width as usize,
            self.height as usize,
            self.format,
        )
    }
}
