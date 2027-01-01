//! NCGR, the DS tile file.
//!
//! Usually compressed inside a ROM; decompress it first.
//!
//! The pixels were compared with ndspy 4.2.0, but ndspy cannot read NCGR files, so what the header
//! fields mean (depth, size in tiles, the linear flag, the mapping that gives `tile_step`) was
//! checked against files written by our own fixture script only. Linear pixels have no reference
//! at all. Damaged and cut files give errors, and images are no larger than the pixels in the file
//! (plus padding to whole tiles). Not tried on real files.
#![no_std]

use cartnip_core::{le, Bytes, Error, Format, Result};
use cartnip_nitro::{payload, NitroFile};
use cartnip_tiles::{unpack_linear, Depth, IndexedImage, Tiles};

/// Tiles (`.NCGR`).
#[derive(Debug, Clone, Copy)]
pub struct Ncgr<B> {
    data: B,
    depth: Depth,
    size: Option<(u16, u16)>,
    linear: bool,
    mapping: u32,
}

impl<B: Bytes> Format<B> for Ncgr<B> {
    fn parse(src: B) -> Result<Self> {
        let section = NitroFile::open(src, b"RGCN")?.require(b"RAHC")?;
        let head: [u8; 0x18] = section.array_at(0)?;
        let (height, width) = (le::u16(&head, 0), le::u16(&head, 2));
        Ok(Ncgr {
            data: payload(
                &section,
                le::u32(&head, 0x14).into(),
                le::u32(&head, 0x10).into(),
            )?,
            depth: Depth::from_nitro(le::u32(&head, 4))?,
            size: (width != 0xFFFF && height != 0xFFFF).then_some((width, height)),
            linear: head[0xC] != 0,
            mapping: le::u32(&head, 8),
        })
    }
}

impl<B: Bytes> Ncgr<B> {
    /// Bits per pixel.
    pub fn depth(&self) -> Depth {
        self.depth
    }

    /// Width and height in tiles, if the file says.
    pub fn size_in_tiles(&self) -> Option<(u16, u16)> {
        self.size
    }

    /// Whether pixels are stored row by row over the whole image instead of in tiles.
    pub fn is_linear(&self) -> bool {
        self.linear
    }

    /// How many bytes apart consecutive tile numbers of sprites are, or `None` if the tiles are a
    /// sheet, 1024 bytes to a row.
    pub fn tile_step(&self) -> Option<u32> {
        (self.mapping & 0x10 != 0).then(|| 32 << (self.mapping >> 20 & 3))
    }

    /// The pixel data as tiles. Not meaningful if [`is_linear`](Self::is_linear).
    pub fn tiles(&self) -> Tiles<B> {
        Tiles::new(self.data.clone(), self.depth)
    }

    /// The pixel data as stored.
    pub fn data(&self) -> &B {
        &self.data
    }

    /// Decodes to an image, `columns` tiles wide if the file does not say.
    pub fn to_image(&self, columns: usize) -> Result<IndexedImage> {
        let columns = self.size.map_or(columns, |(width, _)| width.into());
        if !self.linear {
            return self.tiles().to_image(columns);
        }
        let width = columns.saturating_mul(8);
        if width == 0 {
            return Err(Error::Invalid("an image needs at least one column"));
        }
        let data = self.data.read_all()?;
        let mut pixels = unpack_linear(&data, self.depth).into_owned();
        let height = pixels.len() / width;
        pixels.truncate(height * width);
        Ok(IndexedImage {
            width,
            height,
            pixels,
        })
    }
}

impl<B: Bytes> cartnip_core::Probe<B> for Ncgr<B> {
    fn probe(src: &B) -> cartnip_core::Confidence {
        use cartnip_core::Confidence;
        match Ncgr::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(cartnip_core::Error::BadMagic { .. } | cartnip_core::Error::OutOfBounds { .. }) => {
                Confidence::No
            }
            Err(_) => Confidence::Maybe,
        }
    }
}

/// Adds [`as_ncgr`](NcgrExt::as_ncgr) to any bytes.
pub trait NcgrExt: Bytes {
    /// Interprets these bytes as tiles.
    #[allow(clippy::wrong_self_convention)]
    fn as_ncgr(self) -> Result<Ncgr<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> NcgrExt for B {}
