//! Game Boy and Game Boy Color ROMs.
//!
//! A ROM is bytes for the cartridge's memory mapper, with a 0x50-byte [`Header`] at 0x100. There is
//! no file system. This crate reads the header, says what the cartridge is made of, and checks the
//! two checksums.
//!
//! ```no_run
//! use cartnip_gb::GbExt;
//!
//! let rom = std::fs::read("game.gb").unwrap();
//! let gb = rom.as_gb()?;
//! let header = gb.header();
//! println!("{}: {} bytes of ROM", header.title().escape_ascii(), header.rom_size().unwrap_or(0));
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! # What was checked, and what was not
//!
//! Headers were compared with RGBDS 1.0.5 `rgbfix`, which wrote the logo, the checksums, the title,
//! the cartridge type, the version, the licensee codes, the flags and the sizes of synthetic ROMs,
//! and with `file` 5.46 (libmagic), which reads the fields of real ROMs. Both checksums agree with
//! what `rgbfix` writes, and the logo with what `rgbfix` writes for the same. The four Pokemon
//! dumps (Red, Blue, Gold and Crystal) were read, read only, by a program outside the repository:
//! the fields agree with `file`, and `rgbfix -v` leaves them unchanged, so both checksums of all
//! four are as `rgbfix` computes them (the pull request has the counts). No game data is kept in
//! the repository.
//!
//! Where sources differ, this is what was chosen:
//!
//! * The title is bytes 0x134 to 0x142 (15) if the CGB flag at 0x143 is 0x80 or 0xC0, otherwise
//!   0x134 to 0x143 (16), up to the first zero. Newer cartridges only use 11 bytes and put a
//!   manufacturer code in the next four ([`Header::manufacturer_code`]), but nothing tells which
//!   cartridges those are, so the title may then run into it.
//! * The licensee is the old code at 0x14B, except that 0x33 means the new one at 0x144 is used.
//!   Both are given as they are.
//! * Only ROM size codes 0 to 8 are known. 0x52, 0x53 and 0x54 (72, 80 and 96 banks) appear in
//!   unofficial lists only, and give `None`. So does RAM size code 1 (which some lists make 2 KiB
//!   and Pan Docs calls unused) and every other code.
//! * An MBC2 cartridge has 512 half-bytes of RAM built in, which the RAM size code (0) does not
//!   count. It is not added to [`Header::ram_size`].
//! * The TPP1 mapper (cartridge type 0xBC, which `rgbfix` can write) is not known.
//!
//! Not checked: cartridge types other than the ones in the real ROMs and in `rgbfix`'s list
//! against anything but `rgbfix` (which takes the names and writes the byte), ROMs with a copier
//! header, and the boot ROM's own rules (it refuses a ROM whose logo or header checksum is wrong;
//! [`Probe`] is stricter than [`Format::parse`] for that reason, which accepts any header that is
//! there, as emulators do).
#![no_std]

use cartnip_core::{be, Bytes, Confidence, Format, Probe, Result};

/// Where the header starts.
const START: u64 = 0x100;
/// Bytes in the header, 0x100 to 0x14F.
const SIZE: usize = 0x50;

/// The bitmap the boot ROM compares with the header, and draws. Starts at 0x104.
const LOGO: [u8; 48] = [
    0xCE, 0xED, 0x66, 0x66, 0xCC, 0x0D, 0x00, 0x0B, 0x03, 0x73, 0x00, 0x83, 0x00, 0x0C, 0x00, 0x0D,
    0x00, 0x08, 0x11, 0x1F, 0x88, 0x89, 0x00, 0x0E, 0xDC, 0xCC, 0x6E, 0xE6, 0xDD, 0xDD, 0xD9, 0x99,
    0xBB, 0xBB, 0x67, 0x63, 0x6E, 0x0E, 0xEC, 0xCC, 0xDD, 0xDC, 0x99, 0x9F, 0xBB, 0xB9, 0x33, 0x3E,
];

/// The mapper chip of a cartridge, which switches banks of ROM and RAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Mapper {
    /// No mapper: 32 KiB of ROM, and RAM that is always there if there is any.
    None,
    /// MBC1.
    Mbc1,
    /// MBC2, with 512 half-bytes of RAM inside the chip.
    Mbc2,
    /// MBC3, which may have a real-time clock.
    Mbc3,
    /// MBC5.
    Mbc5,
    /// MBC6.
    Mbc6,
    /// MBC7, with an accelerometer.
    Mbc7,
    /// MMM01.
    Mmm01,
    /// The Game Boy Camera.
    PocketCamera,
    /// Bandai TAMA5.
    Tama5,
    /// HuC3.
    HuC3,
    /// HuC1.
    HuC1,
}

/// What a cartridge contains, as the type byte at 0x147 says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct CartridgeType {
    /// The mapper.
    pub mapper: Mapper,
    /// Whether there is RAM outside the mapper.
    pub ram: bool,
    /// Whether the RAM keeps its contents with the console off.
    pub battery: bool,
    /// Whether there is a real-time clock.
    pub timer: bool,
    /// Whether there is a rumble motor.
    pub rumble: bool,
    /// Whether there is a tilt sensor.
    pub sensor: bool,
}

impl CartridgeType {
    /// Translates the type byte, or `None` for a value nothing is known about.
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        // mapper, ram, battery, timer, rumble, sensor
        let (mapper, ram, battery, timer, rumble, sensor) = match code {
            0x00 => (Mapper::None, false, false, false, false, false),
            0x01 => (Mapper::Mbc1, false, false, false, false, false),
            0x02 => (Mapper::Mbc1, true, false, false, false, false),
            0x03 => (Mapper::Mbc1, true, true, false, false, false),
            0x05 => (Mapper::Mbc2, false, false, false, false, false),
            0x06 => (Mapper::Mbc2, false, true, false, false, false),
            0x08 => (Mapper::None, true, false, false, false, false),
            0x09 => (Mapper::None, true, true, false, false, false),
            0x0B => (Mapper::Mmm01, false, false, false, false, false),
            0x0C => (Mapper::Mmm01, true, false, false, false, false),
            0x0D => (Mapper::Mmm01, true, true, false, false, false),
            0x0F => (Mapper::Mbc3, false, true, true, false, false),
            0x10 => (Mapper::Mbc3, true, true, true, false, false),
            0x11 => (Mapper::Mbc3, false, false, false, false, false),
            0x12 => (Mapper::Mbc3, true, false, false, false, false),
            0x13 => (Mapper::Mbc3, true, true, false, false, false),
            0x19 => (Mapper::Mbc5, false, false, false, false, false),
            0x1A => (Mapper::Mbc5, true, false, false, false, false),
            0x1B => (Mapper::Mbc5, true, true, false, false, false),
            0x1C => (Mapper::Mbc5, false, false, false, true, false),
            0x1D => (Mapper::Mbc5, true, false, false, true, false),
            0x1E => (Mapper::Mbc5, true, true, false, true, false),
            0x20 => (Mapper::Mbc6, false, false, false, false, false),
            0x22 => (Mapper::Mbc7, true, true, false, true, true),
            0xFC => (Mapper::PocketCamera, false, false, false, false, false),
            0xFD => (Mapper::Tama5, false, false, false, false, false),
            0xFE => (Mapper::HuC3, false, false, false, false, false),
            0xFF => (Mapper::HuC1, true, true, false, false, false),
            _ => return None,
        };
        Some(CartridgeType {
            mapper,
            ram,
            battery,
            timer,
            rumble,
            sensor,
        })
    }
}

/// What the CGB flag at 0x143 says about Game Boy Color support.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CgbSupport {
    /// The flag is neither 0x80 nor 0xC0, so the game is for the original Game Boy.
    No,
    /// 0x80: uses Color features, and also works on the original Game Boy.
    Compatible,
    /// 0xC0: works only on a Game Boy Color.
    Only,
}

/// Where the game was sold, as the byte at 0x14A says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Destination {
    /// 0.
    Japan,
    /// 1.
    Overseas,
}

/// The 80 bytes at 0x100 of a ROM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    raw: [u8; SIZE],
}

impl Header {
    /// The four bytes the CPU runs first, usually a `nop` and a `jp`.
    #[must_use]
    pub fn entry_point(&self) -> [u8; 4] {
        cartnip_core::le::array(&self.raw, 0)
    }
    /// The logo bitmap at 0x104.
    #[must_use]
    pub fn logo(&self) -> &[u8; 48] {
        self.raw[4..52].first_chunk().expect("48 bytes")
    }
    /// Whether the logo is the one the boot ROM expects. It refuses to start the game otherwise.
    #[must_use]
    pub fn has_logo(&self) -> bool {
        *self.logo() == LOGO
    }
    /// The title, without its zero padding. See the crate documentation for its length.
    #[must_use]
    pub fn title(&self) -> &[u8] {
        let len = if self.cgb_support() == CgbSupport::No {
            16
        } else {
            15
        };
        cartnip_core::trim_zero(&self.raw[0x34..0x34 + len])
    }
    /// The four bytes at 0x13F, which are a manufacturer code on newer cartridges and the end of
    /// the title on older ones.
    #[must_use]
    pub fn manufacturer_code(&self) -> [u8; 4] {
        cartnip_core::le::array(&self.raw, 0x3F)
    }
    /// The byte at 0x143.
    #[must_use]
    pub fn cgb_flag(&self) -> u8 {
        self.raw[0x43]
    }
    /// What the flag says about Game Boy Color support.
    #[must_use]
    pub fn cgb_support(&self) -> CgbSupport {
        match self.cgb_flag() {
            0x80 => CgbSupport::Compatible,
            0xC0 => CgbSupport::Only,
            _ => CgbSupport::No,
        }
    }
    /// The two characters of the new licensee code at 0x144, used if [`old_licensee`] is 0x33.
    ///
    /// [`old_licensee`]: Header::old_licensee
    #[must_use]
    pub fn new_licensee(&self) -> [u8; 2] {
        cartnip_core::le::array(&self.raw, 0x44)
    }
    /// The byte at 0x146, which is 3 for a game that uses Super Game Boy features.
    #[must_use]
    pub fn sgb_flag(&self) -> u8 {
        self.raw[0x46]
    }
    /// Whether the SGB flag is set *and* the old licensee is 0x33, as the Super Game Boy needs
    /// both.
    #[must_use]
    pub fn supports_sgb(&self) -> bool {
        self.sgb_flag() == 3 && self.old_licensee() == 0x33
    }
    /// The type byte at 0x147.
    #[must_use]
    pub fn cartridge_code(&self) -> u8 {
        self.raw[0x47]
    }
    /// What the type byte says the cartridge contains, if it is a known one.
    #[must_use]
    pub fn cartridge_type(&self) -> Option<CartridgeType> {
        CartridgeType::from_code(self.cartridge_code())
    }
    /// The size code at 0x148.
    #[must_use]
    pub fn rom_size_code(&self) -> u8 {
        self.raw[0x48]
    }
    /// Bytes of ROM: 32 KiB shifted left by the code, for the codes 0 to 8.
    #[must_use]
    pub fn rom_size(&self) -> Option<u32> {
        (self.rom_size_code() <= 8).then(|| 0x8000 << self.rom_size_code())
    }
    /// The RAM size code at 0x149.
    #[must_use]
    pub fn ram_size_code(&self) -> u8 {
        self.raw[0x49]
    }
    /// Bytes of cartridge RAM. See the crate documentation for the codes that give `None`.
    #[must_use]
    pub fn ram_size(&self) -> Option<u32> {
        match self.ram_size_code() {
            0 => Some(0),
            2 => Some(8 << 10),
            3 => Some(32 << 10),
            4 => Some(128 << 10),
            5 => Some(64 << 10),
            _ => None,
        }
    }
    /// The destination code at 0x14A.
    #[must_use]
    pub fn destination(&self) -> Option<Destination> {
        match self.raw[0x4A] {
            0 => Some(Destination::Japan),
            1 => Some(Destination::Overseas),
            _ => None,
        }
    }
    /// The old licensee code at 0x14B. 0x33 means "see [`new_licensee`](Header::new_licensee)".
    #[must_use]
    pub fn old_licensee(&self) -> u8 {
        self.raw[0x4B]
    }
    /// The revision of the game, starting at 0.
    #[must_use]
    pub fn version(&self) -> u8 {
        self.raw[0x4C]
    }
    /// The header checksum stored at 0x14D.
    #[must_use]
    pub fn checksum(&self) -> u8 {
        self.raw[0x4D]
    }
    /// The header checksum the bytes 0x134 to 0x14C give. The boot ROM refuses a game where it
    /// differs from [`checksum`](Header::checksum).
    #[must_use]
    pub fn expected_checksum(&self) -> u8 {
        self.raw[0x34..0x4D]
            .iter()
            .fold(0u8, |sum, b| sum.wrapping_sub(*b).wrapping_sub(1))
    }
    /// The checksum of the whole ROM stored at 0x14E, most significant byte first. The console
    /// does not check it.
    #[must_use]
    pub fn global_checksum(&self) -> u16 {
        be::u16(&self.raw, 0x4E)
    }
    /// The header's bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; SIZE] {
        &self.raw
    }
}

/// A Game Boy or Game Boy Color ROM.
#[derive(Debug, Clone, Copy)]
pub struct Gb<B> {
    src: B,
    header: Header,
}

impl<B: Bytes> Format<B> for Gb<B> {
    /// Reads the header. Nothing in it is required to be right: see [`Probe`].
    fn parse(src: B) -> Result<Self> {
        let header = Header {
            raw: src.array_at(START)?,
        };
        Ok(Gb { src, header })
    }
}

impl<B: Bytes> Probe<B> for Gb<B> {
    /// The logo's first bytes are the magic number, and the whole logo and the header checksum,
    /// which the boot ROM checks, must agree for [`Certain`](Confidence::Certain).
    fn probe(src: &B) -> Confidence {
        Confidence::from_magic(src, START + 4, b"\xCE\xED\x66\x66", || {
            Gb::parse(src.clone()).is_ok_and(|gb| {
                gb.header.has_logo() && gb.header.checksum() == gb.header.expected_checksum()
            })
        })
    }
}

impl<B: Bytes> Gb<B> {
    /// The header.
    pub fn header(&self) -> &Header {
        &self.header
    }

    /// The checksum the whole ROM gives: the sum of all bytes except the two at 0x14E, modulo
    /// 65536. Compare it with [`Header::global_checksum`].
    ///
    /// Reads the ROM into memory if it is not there yet.
    pub fn expected_global_checksum(&self) -> Result<u16> {
        let data = self.src.read_all()?;
        let sum = data
            .iter()
            .fold(0u16, |sum, &b| sum.wrapping_add(u16::from(b)));
        let stored = &data[0x14E..0x150];
        Ok(sum
            .wrapping_sub(u16::from(stored[0]))
            .wrapping_sub(u16::from(stored[1])))
    }

    /// The whole ROM as bytes.
    pub fn into_inner(self) -> B {
        self.src
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_gb`](GbExt::as_gb) to any bytes.
    pub trait GbExt {
        /// Interprets these bytes as a Game Boy ROM.
        fn as_gb -> Gb;
    }
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    use super::*;
    use alloc::vec;

    fn rom() -> alloc::vec::Vec<u8> {
        let mut rom = vec![0; 0x8000];
        rom[0x104..0x134].copy_from_slice(&LOGO);
        rom
    }

    #[test]
    fn checksums_count_as_the_boot_rom_does() {
        let mut rom = rom();
        rom[0x134] = 1;
        // 0 - 1 - 1 for the first byte, then 0 - 0 - 1 for each of the other 24.
        let gb = rom.as_gb().unwrap();
        assert_eq!(gb.header().expected_checksum(), 0u8.wrapping_sub(2 + 24));
        assert_eq!(Gb::probe(&&rom[..]), Confidence::Likely);
        rom[0x14D] = gb.header().expected_checksum();
        assert_eq!(Gb::probe(&&rom[..]), Confidence::Certain);
        // The global sum leaves out its own two bytes.
        rom[0x14E] = 0xFF;
        rom[0x14F] = 0xFF;
        let sum = LOGO.iter().map(|&b| u16::from(b)).sum::<u16>() + 1 + u16::from(rom[0x14D]);
        assert_eq!(rom.as_gb().unwrap().expected_global_checksum(), Ok(sum));
    }

    #[test]
    fn title_is_shorter_with_a_color_flag() {
        let mut rom = rom();
        rom[0x134..0x144].copy_from_slice(b"ABCDEFGHIJKLMNOP");
        assert_eq!(rom.as_gb().unwrap().header().title(), b"ABCDEFGHIJKLMNOP");
        rom[0x143] = 0x80;
        assert_eq!(rom.as_gb().unwrap().header().title(), b"ABCDEFGHIJKLMNO");
    }

    #[test]
    fn codes_outside_the_tables_are_none() {
        assert!(CartridgeType::from_code(0x04).is_none());
        assert!(CartridgeType::from_code(0xBC).is_none());
        let mut rom = rom();
        rom[0x148] = 0x52;
        rom[0x149] = 1;
        let header = *rom.as_gb().unwrap().header();
        assert_eq!((header.rom_size(), header.ram_size()), (None, None));
        rom[0x148] = 8;
        assert_eq!(rom.as_gb().unwrap().header().rom_size(), Some(8 << 20));
    }
}
