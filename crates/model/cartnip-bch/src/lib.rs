//! BCH, the 3DS's H3D container for models, textures and animations.
//!
//! A BCH has a header, a table of fifteen dictionaries (models, materials, textures, animations and
//! so on) in the `contents` section, and the sections the contents point into: names, GPU command
//! lists, raw data, and a table that says which pointers are relative to which section. This crate
//! reads the header, the dictionaries with their names, and the textures. The objects of the
//! other dictionaries are handed out as bytes, and not read any further.
//!
//! ```no_run
//! use cartnip_bch::BchExt;
//!
//! let file = std::fs::read("pokemon.bch").unwrap();
//! for texture in file.as_bch()?.textures()? {
//!     let texture = texture?;
//!     println!("{} {}x{}", texture.name()?, texture.width(), texture.height());
//!     let pixels = texture.to_rgba8(0)?;
//! }
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! # How pointers are read
//!
//! Pointers in the file are offsets into a section, and the relocation table adds the section's
//! address to each. This crate does not apply the table. It adds the section that a field
//! is known to point into (the names to the strings section, everything in the contents to the
//! contents, the command lists to the commands), which is what the relocation table says for all
//! of them in every file tried. The one place where the section varies is the address of a texture's
//! pixels, in raw data or in the extended raw data: there the relocation table is searched for the
//! pointer, as SPICA does.
//!
//! # What was checked, and what was not
//!
//! SPICA (gdkchan, Unlicense, C#, commit `82acbd6`) wrote textures of the 14 formats as BCH
//! (version 0x21), and the same textures as versions 7, 8 and 0x20, and read them back: this crate
//! gives the same header, names and pixels (see `tools/make_fixtures.py`). The real files agree
//! too: 61,124 different BCH files found by their magic number in the archives of a Pokemon X
//! ROM, all version 7, give the same names in all fifteen dictionaries (4,662 models, 22,818
//! materials, 8,209 shaders, 35,101 material animations, 16,922 visibility animations and so on) and
//! the same 30,578 textures as SPICA reads, down to the pixels of every face of the 26 cube maps,
//! compared by a hash. Formats there: RGBA8, RGB8, RGBA5551, RGB565, RGBA4, LA8, L8, A8, LA4, L4,
//! A4, ETC1 and ETC1A4 (no HILO8); up to 5 mip levels. Damaged and cut files give errors, and memory
//! stays proportional to the file.
//!
//! Not checked: any real file that is not version 7, so the versions 8 to 0x21 are known only
//! from what SPICA writes and reads (its writer and reader share their code, so that is a weaker
//! test); the names of the objects themselves (this crate gives the names of the dictionary's
//! tree); textures that have more than six addresses or 2 to 5 (refused). Versions below 7 and
//! above 0x21 are refused, as nothing is known of them here.
//!
//! Not done: models, materials, shaders, LUTs, lights, cameras, fogs, scenes and animations are
//! handed out as objects with a name, not read. Only the first mip level is decoded. The object of
//! an entry is given from its start to the end of the file, as its size is not stored.
#![no_std]

extern crate alloc;

mod dict;
mod texture;

pub use cartnip_pica200::TextureFormat;
pub use dict::{Dictionary, Entry};
pub use texture::{Texture, TextureKind};

use cartnip_core::{le, Bytes, Error, Format, Result};

/// A range of the file: where a section is and how long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Section {
    pub start: u64,
    pub len: u64,
}

/// The fifteen dictionaries of the contents, in file order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Kind {
    /// Models.
    Models,
    /// Materials, as they were before they were put into the models.
    Materials,
    /// Shaders.
    Shaders,
    /// Textures.
    Textures,
    /// Look-up tables, for lighting.
    Luts,
    /// Lights.
    Lights,
    /// Cameras.
    Cameras,
    /// Fogs.
    Fogs,
    /// Skeleton animations.
    SkeletalAnimations,
    /// Material animations.
    MaterialAnimations,
    /// Visibility animations.
    VisibilityAnimations,
    /// Light animations.
    LightAnimations,
    /// Camera animations.
    CameraAnimations,
    /// Fog animations.
    FogAnimations,
    /// Scenes.
    Scenes,
}

impl Kind {
    /// All of them, in file order.
    pub const ALL: [Kind; 15] = [
        Kind::Models,
        Kind::Materials,
        Kind::Shaders,
        Kind::Textures,
        Kind::Luts,
        Kind::Lights,
        Kind::Cameras,
        Kind::Fogs,
        Kind::SkeletalAnimations,
        Kind::MaterialAnimations,
        Kind::VisibilityAnimations,
        Kind::LightAnimations,
        Kind::CameraAnimations,
        Kind::FogAnimations,
        Kind::Scenes,
    ];
}

/// A BCH file.
#[derive(Debug, Clone, Copy)]
pub struct Bch<B> {
    src: B,
    backward: u8,
    forward: u8,
    converter: u16,
    flags: u8,
    contents: Section,
    strings: Section,
    commands: Section,
    raw: Section,
    raw_ext: Option<Section>,
    relocation: Section,
}

/// The size of the contents table: fifteen dictionaries of a list pointer, a count and a tree pointer.
const TABLE: u64 = 15 * 12;

impl<B: Bytes> Format<B> for Bch<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"BCH\0")?;
        let version: [u8; 4] = src.array_at(4)?;
        let (backward, forward) = (version[0], version[1]);
        if !(7..=0x21).contains(&backward) {
            return Err(Error::Unsupported("version"));
        }
        if forward < backward {
            return Err(Error::Invalid("version"));
        }
        // From version 0x21 on there is a second raw data section.
        let ext = backward >= 0x21;
        let sections = if ext { 6 } else { 5 };
        let head: [u8; 0x30] = src.array_at(8)?;
        let word = |i: usize| u64::from(le::u32(&head, i * 4));
        let section = |i: usize| -> Result<Section> {
            let (start, len) = (word(i), word(sections + i));
            start
                .checked_add(len)
                .filter(|&end| end <= src.size())
                .ok_or(Error::Invalid("section is larger than the file"))?;
            Ok(Section { start, len })
        };
        let (contents, strings, commands, raw) =
            (section(0)?, section(1)?, section(2)?, section(3)?);
        let (raw_ext, relocation) = if ext {
            (Some(section(4)?), section(5)?)
        } else {
            (None, section(4)?)
        };
        // Then the lengths of what is not initialised, and from version 8 the flags.
        let flags = if backward >= 8 {
            src.u8_at(16 + 8 * sections as u64)?
        } else {
            0
        };
        if contents.len < TABLE {
            return Err(Error::Invalid("contents are too short"));
        }
        if relocation.len % 4 != 0 {
            return Err(Error::Invalid("relocation table size"));
        }
        Ok(Bch {
            src,
            backward,
            forward,
            converter: le::u16(&version, 2),
            flags,
            contents,
            strings,
            commands,
            raw,
            raw_ext,
            relocation,
        })
    }
}

cartnip_core::probe_by_magic!(Bch, b"BCH\0");

impl<B: Bytes> Bch<B> {
    /// The oldest version of the format that can read this file.
    #[must_use]
    pub fn backward_compatibility(&self) -> u8 {
        self.backward
    }

    /// The version of the format the file was written as.
    #[must_use]
    pub fn forward_compatibility(&self) -> u8 {
        self.forward
    }

    /// The version of the tool that converted the file.
    #[must_use]
    pub fn converter_version(&self) -> u16 {
        self.converter
    }

    /// The flags byte of the header, which versions before 8 do not have (0 here).
    #[must_use]
    pub fn flags(&self) -> u8 {
        self.flags
    }

    /// One of the fifteen dictionaries, possibly empty.
    pub fn dictionary(&self, kind: Kind) -> Result<Dictionary<B>> {
        Dictionary::new(self, self.contents.start + 12 * kind as u64)
    }

    /// The textures. Each is read only when it is asked for.
    pub fn textures(&self) -> Result<impl ExactSizeIterator<Item = Result<Texture<B>>> + '_> {
        let dictionary = self.dictionary(Kind::Textures)?;
        Ok((0..dictionary.len()).map(move |i| Texture::new(self, dictionary.entry(i)?)))
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_bch`](BchExt::as_bch) to any bytes.
    pub trait BchExt {
        /// Interprets these bytes as a BCH file.
        fn as_bch -> Bch;
    }
}
