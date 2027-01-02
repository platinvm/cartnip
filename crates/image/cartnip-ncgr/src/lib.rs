//! NCGR, the DS tile file.
//!
//! Usually compressed inside a ROM; decompress it first.
//!
//! The pixels were compared with ndspy 4.2.0, but ndspy cannot read NCGR files, so what the header
//! fields mean (depth, size in tiles, the linear flag, the mapping that gives `tile_step`) was
//! checked against files written by our own fixture script only. Linear pixels have no reference
//! at all. Damaged and cut files give errors, and images are no larger than the pixels in the file
//! (plus padding to whole tiles).
//!
//! # A size of the pixel data that is larger than its section
//!
//! Among about 15,000 NCGRs in the Pokemon Platinum and HeartGold ROMs (read only, none are kept
//! here), one in each has a declared pixel size (320 bytes, 10 tiles, which is also
//! the width times the height it declares) is 8 bytes more than its `RAHC` section
//! has room for: the section size, and the file size of the header, are 8 too small, and the file goes on with
//! the last 8 bytes of pixels. Cutting the data at the section loses the last tile of the image.
//! NitroPaint, which trusts the declared size, reads them. So does this crate: if the file has
//! all of the declared pixel data after the section's start, it is used, even past the section's
//! end; otherwise the data is cut at the end of the section (or the file). The declared size is
//! not checked against anything independent other than that reading, and it rests on those two
//! files. It only applies when no section follows `RAHC`, so that the pixels never reach into
//! the bytes of another section.
//!
//! # A section size larger than the file
//!
//! 3,341 of the 9,324 NCGRs of Pokemon Black (version 0x0101) store a `RAHC` size larger than the
//! whole file, although the declared pixels fit. `cartnip-nitro` cuts a last section to the end
//! of the file, so they are read. If the declared pixels do not fit in what is left, the file
//! is cut and gives an error.
#![no_std]

extern crate alloc;

use alloc::{borrow::Cow, vec::Vec};
use cartnip_core::{le, Bytes, Error, Format, Result};
use cartnip_nitro::NitroFile;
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
        let file = NitroFile::parse(src.clone(), b"RGCN")?;
        let part = file.require_section(b"RAHC")?;
        let section = part.data.clone();
        let head: [u8; 0x18] = section.array_at(0)?;
        let (height, width) = (le::u16(&head, 0), le::u16(&head, 2));
        let (size, offset) = (
            u64::from(le::u32(&head, 0x10)),
            u64::from(le::u32(&head, 0x14)),
        );
        let mut data = part.payload(offset, size)?;
        // Some files store a section size that is too small for the pixels they declare, and
        // the file goes on after it. If the whole declared size is there, use it.
        if size > section.size().saturating_sub(offset) {
            if let Some(start) = last_section_start(&file, b"RAHC")? {
                if let Ok(whole) = src.slice(start + 8 + offset, size) {
                    data = whole;
                }
            }
        }
        Ok(Ncgr {
            data,
            depth: Depth::from_nitro(le::u32(&head, 4))?,
            size: (width != 0xFFFF && height != 0xFFFF).then_some((width, height)),
            linear: head[0xC] != 0,
            mapping: le::u32(&head, 8),
        })
    }
}

/// Where the first section tagged `magic` starts in the file, counting from its header, if no
/// section follows it. The header size is 16, which `NitroFile::open` requires.
fn last_section_start<B: Bytes>(file: &NitroFile<B>, magic: &[u8; 4]) -> Result<Option<u64>> {
    let mut start = 16;
    let mut found = None;
    for section in file.sections() {
        let section = section?;
        if found.is_some() {
            // Something follows: the bytes after the section may be its own.
            return Ok(None);
        }
        if &section.magic == magic {
            found = Some(start);
        }
        start += section.data.size() + 8;
    }
    Ok(found)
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

    /// The pixel data as tiles. Not meaningful if [`is_linear`](Self::is_linear): see
    /// [`tile_data`](Self::tile_data).
    pub fn tiles(&self) -> Tiles<B> {
        Tiles::new(self.data.clone(), self.depth)
    }

    /// The pixel data cut into tiles if it is stored as one picture, and as it is if not. This is what sprites
    /// take their tiles from. A picture of no given width is 32 tiles wide, as a sheet is.
    pub fn tile_data(&self) -> Result<Cow<'_, [u8]>> {
        let data = self.data.read_all()?;
        if !self.linear {
            return Ok(data);
        }
        let columns = self.size.map_or(32, |(width, _)| usize::from(width)).max(1);
        let line = self.depth.tile_size() / 8;
        let mut out = Vec::with_capacity(data.len());
        // Rows of whole tiles only.
        for row in data.chunks_exact(columns * line * 8) {
            for column in 0..columns {
                for y in 0..8 {
                    out.extend_from_slice(&row[(y * columns + column) * line..][..line]);
                }
            }
        }
        Ok(Cow::Owned(out))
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

cartnip_core::probe_by_magic!(Ncgr, b"RGCN");

cartnip_core::ext_trait! {
    /// Adds [`as_ncgr`](NcgrExt::as_ncgr) to any bytes.
    pub trait NcgrExt {
        /// Interprets these bytes as tiles.
        fn as_ncgr -> Ncgr;
    }
}
