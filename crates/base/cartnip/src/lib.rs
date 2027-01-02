//! Every cartnip crate in one place: readers for the file formats of the GBA, DS and 3DS.
//!
//! Each format is its own crate, re-exported here as a module behind a feature of the same name:
//! `cartnip::narc` is `cartnip-narc`, with the feature `narc`. With no feature chosen, there is
//! nothing here. A feature turns on those of the crates it is built on, so `nds` also gives
//! `cartnip::core` and `cartnip::nitrofs`. `full` turns on everything.
//!
//! ```toml
//! cartnip = { git = "https://github.com/platinvm/cartnip", features = ["nds", "narc", "lz10"] }
//! ```
//!
//! Containers return bytes and leave their meaning to the caller, so reading a file deep inside
//! others is a matter of handing the bytes on:
//!
//! ```
//! # #[cfg(all(feature = "nds", feature = "narc", feature = "cx"))]
//! # fn read(rom: &[u8]) -> cartnip::core::Result<()> {
//! use cartnip::{cx::CxExt, narc::NarcExt, nds::NdsExt};
//!
//! let rom = rom.as_nds()?;
//! if let Some(archive) = rom.file_by_path("data/graphics.narc")? {
//!     let packed = archive.as_narc()?.file(0)?;
//!     let plain = packed.decompress()?;
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # Features
//!
//! **Shared**
//!
//! - `core`: Byte sources, zero-copy views and the traits every format crate here implements
//! - `bgr555`: BGR555 colours and palettes of the GBA and DS
//! - `tiles`: 4bpp and 8bpp tiles and tile map entries of the GBA and DS
//!
//! **Compression**
//!
//! - `lz10`: LZ10 (LZ77 type 0x10) decompression for GBA, DS and 3DS
//! - `lz11`: LZ11 (LZ77 type 0x11) decompression for DS and 3DS
//! - `huffman`: GBA and DS BIOS Huffman decompression
//! - `rle`: GBA and DS BIOS run-length decompression
//! - `blz`: Backwards LZ decompression for DS and 3DS code
//! - `cx`: Decompression of any GBA or DS BIOS scheme
//! - `cx-common`: Shared header and decoding plumbing of the GBA and DS BIOS compression schemes
//! - `yay0`: Yay0 (SZP) decompression for Nintendo 64 and GameCube games
//! - `yaz0`: Yaz0 decompression for GameCube, Wii, Wii U and Switch games
//!
//! **Game Boy, GBA and their saves**
//!
//! - `gb`: Game Boy and Game Boy Color ROM header and checksums
//! - `gba`: GBA ROM header, pointers and compressed data scanning
//! - `gba-save`: Which kind of save memory a GBA ROM uses, found from the library strings in it
//! - `ds-save`: DS save files: raw .sav, the DeSmuME .dsv footer and the no$gba format
//! - `planar`: Bitplane tiles of the Game Boy, NES, SNES and other consoles
//!
//! **DS graphics and models**
//!
//! - `nclr`: DS NCLR palettes
//! - `ncgr`: DS NCGR tiles
//! - `nscr`: DS NSCR screens
//! - `ncer`: DS NCER sprite cells
//! - `nanr`: DS NANR cell animations
//! - `nsbtx`: DS NSBTX model textures
//! - `nsbmd`: DS NSBMD models
//! - `nitro3d`: The container and dictionaries shared by DS 3D files
//! - `nsbca`: DS NSBCA joint animations
//! - `nsbma`: DS NSBMA material colour animations
//! - `nsbta`: DS NSBTA texture animations
//! - `nsbtp`: DS NSBTP texture pattern animations
//! - `nsbva`: DS NSBVA model part visibility animations
//!
//! **DS text**
//!
//! - `nftr`: DS NFTR bitmap fonts
//!
//! **DS sound**
//!
//! - `swav`: DS SWAV sound samples
//! - `swar`: DS SWAR wave archives
//! - `sdat`: DS SDAT sound archives
//! - `sseq`: DS SSEQ sound sequences
//! - `ssar`: DS SSAR sequence archives
//! - `sbnk`: DS SBNK instrument banks
//! - `strm`: DS STRM sound streams
//!
//! **DS archives and ROMs**
//!
//! - `narc`: DS NARC archives
//! - `nds`: DS ROM header, file system, overlays and banner
//! - `nitro`: The sectioned container shared by DS file formats
//! - `nitrofs`: NitroFS file name and allocation tables
//!
//! **3DS graphics and models**
//!
//! - `pica200`: 3DS PICA200 texture decoding
//! - `bclim`: 3DS BCLIM images
//! - `bch`: 3DS BCH (H3D) model and texture containers
//! - `cgfx`: 3DS CGFX model and texture containers
//! - `cbmd`: CBMD, the banner of 3DS applications
//!
//! **3DS interface and text**
//!
//! - `bclyt`: BCLYT screen layouts
//! - `bclan`: BCLAN layout animations
//! - `bcfnt`: BCFNT bitmap fonts
//! - `msbt`: MSBT message texts of the 3DS, Wii U and Switch
//! - `msbp`: MSBP message projects of the 3DS, Wii U and Switch
//!
//! **3DS textures and archives**
//!
//! - `etc1`: ETC1 texture block decoding
//! - `sarc`: SARC archives
//! - `darc`: 3DS DARC archives
//! - `garc`: 3DS GARC archives
//!
//! **3DS cartridges and titles**
//!
//! - `ctr-romfs`: 3DS RomFS, the read-only file system of a game
//! - `smdh`: 3DS SMDH, the titles and icon of a program
//! - `exefs`: 3DS ExeFS, the code, icon and banner of a program
//! - `ncch`: 3DS NCCH programs and data archives
//! - `ncsd`: 3DS NCSD cartridge images
//! - `cia`: 3DS CIA installable titles
//! - `tmd`: TMD, the title metadata of the 3DS
//! - `ticket`: The right to use a 3DS title
//! - `cro`: CRO, the relocatable modules of the 3DS
//!
//! **3DS audio**
//!
//! - `dsp-adpcm`: DSP-ADPCM, the 4-bit sound codec of the GameCube, Wii, 3DS and later
//! - `bcstm`: BCSTM, the streamed audio of the 3DS
//! - `bcwav`: BCWAV, the sound effects of the 3DS
//!
//! **Other data**
//!
//! - `patch`: IPS, BPS and UPS patch files, as used to share ROM hacks for any console
//! - `aamp`: AAMP, the parameter archives of the Wii U and Switch
//! - `byaml`: BYAML, the binary YAML of the Wii U and Switch
//!
//! `std`, on by default, adds file access and `std::io` adapters to `cartnip::core` (it needs the
//! `core` feature, which every format turns on). Every crate here is `no_std` and needs only
//! `alloc`; with `default-features = false` nothing turns `std` on, and the build is checked for
//! a bare-metal target (`thumbv7m-none-eabi`).
//!
//! # What was checked, and what was not
//!
//! This crate has no code of its own. Each format's documentation says what it was compared with.
//! What is tested here is reading several of them together, from files that ndspy 4.2.0, pyctr
//! 0.7.6 and oead 1.3.0 wrote or read back (`tools/make_fixtures.py`): a DS ROM down to pictures
//! and sound, and a 3DS title and cartridge image down to icon, code and sound. Nothing was tried
//! on real files.
//!
//! Every crate of this repository has a feature here (`tests/features.rs` checks that none is
//! missing). Only the crates named above were read together in the tests of this crate; the
//! roadmap of the repository lists what was checked for each.
#![no_std]

#[cfg(feature = "aamp")]
pub use cartnip_aamp as aamp;
#[cfg(feature = "bcfnt")]
pub use cartnip_bcfnt as bcfnt;
#[cfg(feature = "bch")]
pub use cartnip_bch as bch;
#[cfg(feature = "bclan")]
pub use cartnip_bclan as bclan;
#[cfg(feature = "bclim")]
pub use cartnip_bclim as bclim;
#[cfg(feature = "bclyt")]
pub use cartnip_bclyt as bclyt;
#[cfg(feature = "bcstm")]
pub use cartnip_bcstm as bcstm;
#[cfg(feature = "bcwav")]
pub use cartnip_bcwav as bcwav;
#[cfg(feature = "bgr555")]
pub use cartnip_bgr555 as bgr555;
#[cfg(feature = "blz")]
pub use cartnip_blz as blz;
#[cfg(feature = "byaml")]
pub use cartnip_byaml as byaml;
#[cfg(feature = "cbmd")]
pub use cartnip_cbmd as cbmd;
#[cfg(feature = "cgfx")]
pub use cartnip_cgfx as cgfx;
#[cfg(feature = "cia")]
pub use cartnip_cia as cia;
#[cfg(feature = "core")]
pub use cartnip_core as core;
#[cfg(feature = "cro")]
pub use cartnip_cro as cro;
#[cfg(feature = "ctr-romfs")]
pub use cartnip_ctr_romfs as ctr_romfs;
#[cfg(feature = "cx")]
pub use cartnip_cx as cx;
#[cfg(feature = "cx-common")]
pub use cartnip_cx_common as cx_common;
#[cfg(feature = "darc")]
pub use cartnip_darc as darc;
#[cfg(feature = "ds-save")]
pub use cartnip_ds_save as ds_save;
#[cfg(feature = "dsp-adpcm")]
pub use cartnip_dsp_adpcm as dsp_adpcm;
#[cfg(feature = "etc1")]
pub use cartnip_etc1 as etc1;
#[cfg(feature = "exefs")]
pub use cartnip_exefs as exefs;
#[cfg(feature = "garc")]
pub use cartnip_garc as garc;
#[cfg(feature = "gb")]
pub use cartnip_gb as gb;
#[cfg(feature = "gba")]
pub use cartnip_gba as gba;
#[cfg(feature = "gba-save")]
pub use cartnip_gba_save as gba_save;
#[cfg(feature = "huffman")]
pub use cartnip_huffman as huffman;
#[cfg(feature = "lz10")]
pub use cartnip_lz10 as lz10;
#[cfg(feature = "lz11")]
pub use cartnip_lz11 as lz11;
#[cfg(feature = "msbp")]
pub use cartnip_msbp as msbp;
#[cfg(feature = "msbt")]
pub use cartnip_msbt as msbt;
#[cfg(feature = "nanr")]
pub use cartnip_nanr as nanr;
#[cfg(feature = "narc")]
pub use cartnip_narc as narc;
#[cfg(feature = "ncch")]
pub use cartnip_ncch as ncch;
#[cfg(feature = "ncer")]
pub use cartnip_ncer as ncer;
#[cfg(feature = "ncgr")]
pub use cartnip_ncgr as ncgr;
#[cfg(feature = "nclr")]
pub use cartnip_nclr as nclr;
#[cfg(feature = "ncsd")]
pub use cartnip_ncsd as ncsd;
#[cfg(feature = "nds")]
pub use cartnip_nds as nds;
#[cfg(feature = "nftr")]
pub use cartnip_nftr as nftr;
#[cfg(feature = "nitro")]
pub use cartnip_nitro as nitro;
#[cfg(feature = "nitro3d")]
pub use cartnip_nitro3d as nitro3d;
#[cfg(feature = "nitrofs")]
pub use cartnip_nitrofs as nitrofs;
#[cfg(feature = "nsbca")]
pub use cartnip_nsbca as nsbca;
#[cfg(feature = "nsbma")]
pub use cartnip_nsbma as nsbma;
#[cfg(feature = "nsbmd")]
pub use cartnip_nsbmd as nsbmd;
#[cfg(feature = "nsbta")]
pub use cartnip_nsbta as nsbta;
#[cfg(feature = "nsbtp")]
pub use cartnip_nsbtp as nsbtp;
#[cfg(feature = "nsbtx")]
pub use cartnip_nsbtx as nsbtx;
#[cfg(feature = "nsbva")]
pub use cartnip_nsbva as nsbva;
#[cfg(feature = "nscr")]
pub use cartnip_nscr as nscr;
#[cfg(feature = "patch")]
pub use cartnip_patch as patch;
#[cfg(feature = "pica200")]
pub use cartnip_pica200 as pica200;
#[cfg(feature = "planar")]
pub use cartnip_planar as planar;
#[cfg(feature = "rle")]
pub use cartnip_rle as rle;
#[cfg(feature = "sarc")]
pub use cartnip_sarc as sarc;
#[cfg(feature = "sbnk")]
pub use cartnip_sbnk as sbnk;
#[cfg(feature = "sdat")]
pub use cartnip_sdat as sdat;
#[cfg(feature = "smdh")]
pub use cartnip_smdh as smdh;
#[cfg(feature = "ssar")]
pub use cartnip_ssar as ssar;
#[cfg(feature = "sseq")]
pub use cartnip_sseq as sseq;
#[cfg(feature = "strm")]
pub use cartnip_strm as strm;
#[cfg(feature = "swar")]
pub use cartnip_swar as swar;
#[cfg(feature = "swav")]
pub use cartnip_swav as swav;
#[cfg(feature = "ticket")]
pub use cartnip_ticket as ticket;
#[cfg(feature = "tiles")]
pub use cartnip_tiles as tiles;
#[cfg(feature = "tmd")]
pub use cartnip_tmd as tmd;
#[cfg(feature = "yay0")]
pub use cartnip_yay0 as yay0;
#[cfg(feature = "yaz0")]
pub use cartnip_yaz0 as yaz0;
