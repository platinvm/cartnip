//! CGFX, the 3DS's model, texture and animation container.
//!
//! A CGFX is a header, a `DATA` section with sixteen dictionaries (models, textures, materials,
//! animations and so on), and an `IMAG` section with the pixels. Every dictionary maps names to
//! objects, and every object starts with a type word and a revision. This crate reads the header,
//! the dictionaries with their names, and the textures. The objects of the other dictionaries are
//! handed out as bytes, with their type word, and not read any further.
//!
//! ```no_run
//! use cartnip_cgfx::CgfxExt;
//!
//! let file = std::fs::read("effect.cgfx").unwrap();
//! for texture in file.as_cgfx()?.textures()? {
//!     let texture = texture?;
//!     println!("{} {}x{}", texture.name()?, texture.width(), texture.height());
//!     let pixels = texture.to_rgba8(0)?;
//! }
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! Pointers in the file are relative to their own position, and may point backwards.
//!
//! # What was checked, and what was not
//!
//! SPICA (gdkchan, Unlicense, C#, commit `82acbd6`) wrote one texture of each of the 14 formats
//! as CGFX, at two sizes, and read them back; this crate gives the same names in all sixteen
//! dictionaries (the objects' own and the dictionary tree's) and the same sizes, formats, mip
//! levels and pixels (see `tools/make_fixtures.py`). The pixels of the real Pokemon X files agree
//! too: 3,127 different CGFX files from its archives (every one found by its magic number, also in
//! the middle of an entry and in LZ11-packed entries) give the same names and the same 7,153
//! textures, down to the pixels, as SPICA reads, which is checked by a hash of each image. They
//! are all revision 5.0.0.0, and none has a cube map, a texture reference or more than one mip
//! level; the formats are RGBA8, RGB8, RGBA5551, RGB565, RGBA4, LA8, L8, L4, A4, ETC1 and ETC1A4 (no
//! A8, LA4 or HILO8). Damaged and cut files give errors, and memory stays proportional to the file.
//!
//! Not checked: cube maps and texture references, of which there is neither a real file nor a
//! fixture (the code follows SPICA's classes and is tried only on damaged copies of an image);
//! other revisions than 5.0.0.0 (SPICA's reader has no other layout for the texture object, but
//! no file of another revision was seen); anything inside the other dictionaries. SPICA could not be used to check models: it reads 291 of the 2,536
//! real files that have a model, and throws on the others.
//!
//! Not done: models, materials, shaders, LUTs, scenes, animations, emitters and lights are handed out
//! as objects with a name and a type, not read. Only little-endian files of revisions 2 to 5 are
//! accepted. Only the first mip level is decoded. The object of an entry is given from its start
//! to the end of the file, as its size is not stored.
#![no_std]

extern crate alloc;

mod dict;
mod texture;

pub use cartnip_pica200::TextureFormat;
pub use dict::{Dictionary, Entry};
pub use texture::{Texture, TextureKind};

use cartnip_core::{le, Bytes, Error, Format, Result};

const HEADER: u64 = 0x14;

/// The sixteen dictionaries of the `DATA` section, in file order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Kind {
    /// Models.
    Models,
    /// Textures.
    Textures,
    /// Look-up tables, for lighting.
    Luts,
    /// Materials.
    Materials,
    /// Shaders.
    Shaders,
    /// Cameras.
    Cameras,
    /// Lights.
    Lights,
    /// Fogs.
    Fogs,
    /// Scenes.
    Scenes,
    /// Skeleton animations.
    SkeletalAnimations,
    /// Material animations.
    MaterialAnimations,
    /// Visibility animations.
    VisibilityAnimations,
    /// Camera animations.
    CameraAnimations,
    /// Light animations.
    LightAnimations,
    /// Fog animations.
    FogAnimations,
    /// Particle emitters.
    Emitters,
}

impl Kind {
    /// All of them, in file order.
    pub const ALL: [Kind; 16] = [
        Kind::Models,
        Kind::Textures,
        Kind::Luts,
        Kind::Materials,
        Kind::Shaders,
        Kind::Cameras,
        Kind::Lights,
        Kind::Fogs,
        Kind::Scenes,
        Kind::SkeletalAnimations,
        Kind::MaterialAnimations,
        Kind::VisibilityAnimations,
        Kind::CameraAnimations,
        Kind::LightAnimations,
        Kind::FogAnimations,
        Kind::Emitters,
    ];
}

/// A CGFX file.
#[derive(Debug, Clone, Copy)]
pub struct Cgfx<B> {
    src: B,
    revision: u32,
    data: u64,
}

impl<B: Bytes> Format<B> for Cgfx<B> {
    fn parse(src: B) -> Result<Self> {
        let head: [u8; HEADER as usize] = src.array_at(0)?;
        src.expect_magic(0, b"CGFX")?;
        match le::u16(&head, 4) {
            0xFEFF => {}
            0xFFFE => return Err(Error::Unsupported("big-endian file")),
            _ => return Err(Error::Invalid("byte order mark")),
        }
        let header_size = u64::from(le::u16(&head, 6));
        if header_size < HEADER {
            return Err(Error::Invalid("header size"));
        }
        let revision = le::u32(&head, 8);
        if !(2..=5).contains(&(revision >> 24)) {
            return Err(Error::Unsupported("revision"));
        }
        // What follows the declared size is not part of the file.
        let size = u64::from(le::u32(&head, 0xC));
        if size < header_size + 8 || size > src.size() {
            return Err(Error::Invalid("file size"));
        }
        if le::u32(&head, 0x10) == 0 {
            return Err(Error::Invalid("section count"));
        }
        let src = src.slice(0, size)?;
        src.expect_magic(header_size, b"DATA")?;
        let data_size = u64::from(src.u32_at(header_size + 4)?);
        if data_size < 8 + 16 * 8 || header_size + data_size > size {
            return Err(Error::Invalid("DATA size"));
        }
        Ok(Cgfx {
            src,
            revision,
            data: header_size,
        })
    }
}

cartnip_core::probe_by_magic!(Cgfx, b"CGFX");

impl<B: Bytes> Cgfx<B> {
    /// The revision number, for example `0x0500_0000` for 5.0.0.0.
    #[must_use]
    pub fn revision(&self) -> u32 {
        self.revision
    }

    /// One of the sixteen dictionaries, possibly empty.
    pub fn dictionary(&self, kind: Kind) -> Result<Dictionary<B>> {
        let at = self.data + 8 + 8 * kind as u64;
        Dictionary::new(&self.src, at)
    }

    /// The textures. Each is read only when it is asked for.
    pub fn textures(&self) -> Result<impl ExactSizeIterator<Item = Result<Texture<B>>> + '_> {
        let dictionary = self.dictionary(Kind::Textures)?;
        Ok((0..dictionary.len()).map(move |i| Texture::new(dictionary.entry(i)?)))
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_cgfx`](CgfxExt::as_cgfx) to any bytes.
    pub trait CgfxExt {
        /// Interprets these bytes as a CGFX file.
        fn as_cgfx -> Cgfx;
    }
}
