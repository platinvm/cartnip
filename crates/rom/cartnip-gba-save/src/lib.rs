//! Which kind of save memory a Game Boy Advance game uses.
//!
//! The cartridge has no header field for it. Games are linked with a Nintendo library for their
//! save memory, and each library leaves a version string in the ROM: `EEPROM_V124`, `SRAM_V113`,
//! `SRAM_F_V100`, `FLASH_V126`, `FLASH512_V131`, `FLASH1M_V103`, and `SIIRTC_V001` for the clock. Emulators and
//! flash cartridge tools look for them, and so does this crate.
//!
//! ```
//! use cartnip_gba_save::{detect, Kind};
//!
//! let mut rom = vec![0; 0x100];
//! rom[0x40..0x4C].copy_from_slice(b"FLASH1M_V103");
//! let found = detect(&rom).unwrap();
//! assert_eq!(found.kind, Kind::Flash1M);
//! assert_eq!(found.kind.sizes(), [128 << 10]);
//! ```
//!
//! # Limits
//!
//! * A string is taken as a library only if it is the name, `_V`, and three digits, as the libraries
//!   write it. VBA-M's libretro port, the tool it was compared with, looks for the name and `_` alone,
//!   and so it also "finds" the kind in any text that has it, such as a message or a file name; this
//!   crate does not.
//! * A ROM can contain several libraries (a game that supports two memory chips, or a library that is
//!   linked but unused). [`detect`] picks one by the order VBA-M uses: `FLASH1M`, then `FLASH` or
//!   `FLASH512`, then `EEPROM`, then `SRAM`. [`libraries`] gives all of them.
//! * EEPROM can be 512 bytes or 8 KiB: the string does not say which. Neither does it say whether a game
//!   has a sensor or a link cable. Games that do not use a library (some homebrew, some prototypes) have
//!   none of the strings, and are found as having no save, which is not the same as not saving.
//! * Emulator databases of games known to differ are not included, and save files with a footer from an
//!   emulator (an RTC block) are not read.
//!
//! # What was checked, and what was not
//!
//! Compared with the detection in VBA-M's libretro port (`src/libretro/libretro.cpp`, GPL, commit 756d042):
//! its `find_string` and the autodetect block were compiled on their own (nothing of it is in
//! this repository) and run on the same ROMs as this crate. For the files of `tools/fixtures/gba_save.py`
//! (each library alone and together, in several places, with lookalikes) the kind and the clock agree,
//! except for the lookalikes that the looser search finds and this one refuses, which are listed in
//! the test. The three real ROMs that were at hand (Pokemon Emerald, Fire Red and Sapphire) were
//! compared the same way, read only, and agree: `FLASH1M_V` in all three and `SIIRTC_V` in Emerald and Sapphire only; no game data is kept. No other ROM was tried, so the versions and positions of the strings of other games, and EEPROM and SRAM games, were not seen in real files.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;

/// A kind of save memory, as the library that drives it is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Kind {
    /// `EEPROM_V`: a serial EEPROM of 512 bytes or 8 KiB.
    Eeprom,
    /// `SRAM_V`: 32 KiB of battery-backed RAM.
    Sram,
    /// `SRAM_F_V`: the same, with faster code.
    SramFast,
    /// `FLASH_V`: a 64 KiB flash chip.
    Flash,
    /// `FLASH512_V`: a 64 KiB flash chip, the later library.
    Flash512,
    /// `FLASH1M_V`: a 128 KiB flash chip.
    Flash1M,
}

impl Kind {
    /// The sizes in bytes of the save file, and of the memory.
    #[must_use]
    pub fn sizes(self) -> &'static [usize] {
        match self {
            Kind::Eeprom => &[512, 8 << 10],
            Kind::Sram | Kind::SramFast => &[32 << 10],
            Kind::Flash | Kind::Flash512 => &[64 << 10],
            Kind::Flash1M => &[128 << 10],
        }
    }

    /// The name the library gives itself in the ROM, without `_V` and the version.
    #[must_use]
    pub fn library(self) -> &'static str {
        match self {
            Kind::Eeprom => "EEPROM",
            Kind::Sram => "SRAM",
            Kind::SramFast => "SRAM_F",
            Kind::Flash => "FLASH",
            Kind::Flash512 => "FLASH512",
            Kind::Flash1M => "FLASH1M",
        }
    }

    /// The kinds of memory that hold a save file of this many bytes. Empty for any other length.
    #[must_use]
    pub fn of_size(len: usize) -> &'static [Kind] {
        match len {
            512 | 0x2000 => &[Kind::Eeprom],
            0x8000 => &[Kind::Sram, Kind::SramFast],
            0x10000 => &[Kind::Flash, Kind::Flash512],
            0x20000 => &[Kind::Flash1M],
            _ => &[],
        }
    }

    fn rank(self) -> u8 {
        match self {
            Kind::Flash1M => 0,
            Kind::Flash | Kind::Flash512 => 1,
            Kind::Eeprom => 2,
            Kind::Sram | Kind::SramFast => 3,
        }
    }
}

/// A save library string in a ROM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Library {
    /// The kind of memory.
    pub kind: Kind,
    /// The three digits after `_V`, as a number: `FLASH1M_V103` is 103.
    pub version: u16,
    /// Where the string starts in the ROM.
    pub offset: usize,
}

const NAMES: [(&[u8], Kind); 6] = [
    (b"EEPROM", Kind::Eeprom),
    (b"SRAM_F", Kind::SramFast),
    (b"SRAM", Kind::Sram),
    (b"FLASH512", Kind::Flash512),
    (b"FLASH1M", Kind::Flash1M),
    (b"FLASH", Kind::Flash),
];

/// The version after `_V` at `at`, if it is three digits.
fn version(rom: &[u8], at: usize) -> Option<u16> {
    let digits = rom.get(at + 2..at + 5)?;
    (rom[at] == b'_' && rom[at + 1] == b'V' && digits.iter().all(u8::is_ascii_digit))
        .then(|| digits.iter().fold(0, |n, d| n * 10 + u16::from(d - b'0')))
}

/// Every save library string in the ROM, in order of position.
pub fn libraries(rom: &[u8]) -> impl Iterator<Item = Library> + '_ {
    rom.windows(5).enumerate().filter_map(move |(at, w)| {
        if w[0] != b'_' {
            return None;
        }
        let version = version(rom, at)?;
        let before = &rom[..at];
        // The longest name that ends here: `SRAM_F` before `SRAM`, `FLASH1M` and `FLASH512` before `FLASH`.
        NAMES
            .iter()
            .filter(|(name, _)| before.ends_with(name))
            .max_by_key(|(name, _)| name.len())
            .map(|&(name, kind)| Library {
                kind,
                version,
                offset: at - name.len(),
            })
    })
}

/// The kind of save memory the ROM uses, if it has a library string.
///
/// With several, the order is `FLASH1M`, `FLASH` and `FLASH512`, `EEPROM`, `SRAM` and `SRAM_F`, and the first in the ROM
/// within the same rank.
#[must_use]
pub fn detect(rom: &[u8]) -> Option<Library> {
    libraries(rom).min_by_key(|l| (l.kind.rank(), l.offset))
}

/// Whether the ROM has the library for the real-time clock (`SIIRTC_V` and three digits).
#[must_use]
pub fn has_rtc(rom: &[u8]) -> bool {
    rom.windows(11)
        .any(|w| w.starts_with(b"SIIRTC") && version(w, 6).is_some())
}

/// Every library string, as a list.
#[must_use]
pub fn all(rom: &[u8]) -> Vec<Library> {
    libraries(rom).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_precedence() {
        let mut rom = alloc::vec![0u8; 0x100];
        rom[0x10..0x1C].copy_from_slice(b"SRAM_F_V100\0");
        rom[0x30..0x3B].copy_from_slice(b"EEPROM_V124");
        assert_eq!(detect(&rom).unwrap().kind, Kind::Eeprom);
        let found: Vec<_> = libraries(&rom).collect();
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].kind, found[0].version, found[0].offset),
            (Kind::SramFast, 100, 0x10)
        );
        rom[0x50..0x5B].copy_from_slice(b"FLASH_V126\0");
        rom[0x70..0x7C].copy_from_slice(b"FLASH1M_V103");
        assert_eq!(detect(&rom).unwrap().kind, Kind::Flash1M);
        assert!(!has_rtc(&rom));
        rom[0x90..0x9B].copy_from_slice(b"SIIRTC_V001");
        assert!(has_rtc(&rom));
    }

    #[test]
    fn lookalikes() {
        for text in [
            &b"FLASH1M_V10"[..],
            b"FLASH1M_Vabc",
            b"flash1m_v103",
            b"SRAM_V",
            b"_V123",
            b"FLASH1M V103",
        ] {
            assert_eq!(detect(text), None, "{text:?}");
        }
        assert_eq!(detect(b"FLASH512_V131").unwrap().kind, Kind::Flash512);
        assert_eq!(detect(b"xSRAM_V113").unwrap().offset, 1);
        assert_eq!(Kind::of_size(0x20000), [Kind::Flash1M]);
        assert!(Kind::of_size(1).is_empty());
    }
}
