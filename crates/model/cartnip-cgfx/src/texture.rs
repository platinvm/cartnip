use crate::dict::{pointer, Entry};
use alloc::{string::String, vec::Vec};
use cartnip_core::{le, Bytes, Error, Result};
use cartnip_pica200::TextureFormat;

/// What a texture object holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextureKind {
    /// One image.
    Image,
    /// Six images, for a cube map: +x, -x, +y, -y, +z, -z.
    Cube,
    /// A path to a texture in another file. It has no pixels.
    Reference,
}

/// A texture of a CGFX: its size and format, and where its pixels are.
#[derive(Debug, Clone, Copy)]
pub struct Texture<B> {
    entry: Entry<B>,
    kind: TextureKind,
    width: u32,
    height: u32,
    mip_levels: u32,
    format: TextureFormat,
}

/// Where the pointers to the images start in the object.
const IMAGES: u64 = 0x38;

impl<B: Bytes> Texture<B> {
    pub(crate) fn new(entry: Entry<B>) -> Result<Self> {
        let kind = match entry.object_type()? {
            0x2000_0011 => TextureKind::Image,
            0x2000_0009 => TextureKind::Cube,
            0x2000_0004 => {
                return Ok(Texture {
                    entry,
                    kind: TextureKind::Reference,
                    width: 0,
                    height: 0,
                    mip_levels: 0,
                    format: TextureFormat::Rgba8,
                })
            }
            _ => return Err(Error::Invalid("texture type")),
        };
        let head: [u8; IMAGES as usize] = entry.source().array_at(entry.object_at())?;
        entry
            .source()
            .expect_magic(entry.object_at() + 4, b"TXOB")?;
        let format =
            TextureFormat::from_gpu(le::u32(&head, 0x34)).ok_or(Error::Invalid("pixel format"))?;
        let (height, width) = (le::u32(&head, 0x18), le::u32(&head, 0x1C));
        if width == 0 || height == 0 {
            return Err(Error::Invalid("texture has no pixels"));
        }
        Ok(Texture {
            entry,
            kind,
            width,
            height,
            mip_levels: le::u32(&head, 0x28),
            format,
        })
    }

    /// Its name.
    pub fn name(&self) -> Result<String> {
        self.entry.object_name()
    }

    /// Whether this is an image, a cube map or a reference.
    #[must_use]
    pub fn kind(&self) -> TextureKind {
        self.kind
    }

    /// Width in pixels; 0 for a reference.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels; 0 for a reference.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The number of mip levels, counting the full-size image; 0 for a reference.
    #[must_use]
    pub fn mip_levels(&self) -> u32 {
        self.mip_levels
    }

    /// The pixel format, which is the GPU's own. For a reference, `Rgba8` and nothing else.
    #[must_use]
    pub fn format(&self) -> TextureFormat {
        self.format
    }

    /// The number of images: 1, 6 for a cube map, 0 for a reference.
    #[must_use]
    pub fn faces(&self) -> usize {
        match self.kind {
            TextureKind::Image => 1,
            TextureKind::Cube => 6,
            TextureKind::Reference => 0,
        }
    }

    /// The stored pixels of one face, as the GPU reads them: all mip levels, one after the other.
    pub fn data(&self, face: usize) -> Result<B> {
        if face >= self.faces() {
            return Err(Error::Invalid("no such face"));
        }
        let src = self.entry.source();
        let image = pointer(src, self.entry.object_at() + IMAGES + 4 * face as u64)?
            .ok_or(Error::Invalid("image pointer"))?;
        let head: [u8; 0x10] = src.array_at(image)?;
        if le::u32(&head, 0) != self.height || le::u32(&head, 4) != self.width {
            return Err(Error::Invalid("image size"));
        }
        let start = pointer(src, image + 0xC)?.ok_or(Error::Invalid("pixel pointer"))?;
        src.slice(start, le::u32(&head, 8).into())
    }

    /// Decodes the first mip level of a face to RGBA, 8 bits per channel, top row first.
    ///
    /// Sizes that are not multiples of 8 are refused, as the GPU does not have them either.
    pub fn to_rgba8(&self, face: usize) -> Result<Vec<u8>> {
        let data = self.data(face)?;
        let (width, height) = (
            usize::try_from(self.width).map_err(|_| Error::Invalid("texture size"))?,
            usize::try_from(self.height).map_err(|_| Error::Invalid("texture size"))?,
        );
        // Only what the first level needs is read, not the whole buffer.
        let need = self
            .format
            .size_of(width, height)
            .ok_or(Error::Invalid("texture size"))?;
        let need = u64::try_from(need).map_err(|_| Error::Invalid("texture size"))?;
        let bytes = data.slice(0, need.min(data.size()))?;
        cartnip_pica200::decode(&bytes.read_all()?, width, height, self.format)
    }
}
