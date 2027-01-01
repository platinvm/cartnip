use crate::{crc16, Cpu};
use cartnip_core::le;

/// The first 512 bytes of a ROM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    raw: [u8; 0x200],
}

impl Header {
    pub(crate) fn new(raw: [u8; 0x200]) -> Self {
        Header { raw }
    }

    fn pair(&self, at: usize) -> (u32, u32) {
        (le::u32(&self.raw, at), le::u32(&self.raw, at + 4))
    }

    /// The title, without its zero padding.
    pub fn title(&self) -> &[u8] {
        let title = &self.raw[..12];
        &title[..title.iter().position(|&b| b == 0).unwrap_or(12)]
    }
    /// The four-character game code. The last character is the region.
    pub fn game_code(&self) -> [u8; 4] {
        le::array(&self.raw, 0x0C)
    }
    /// The two-character publisher code.
    pub fn maker_code(&self) -> [u8; 2] {
        le::array(&self.raw, 0x10)
    }
    /// 0 for DS, 2 for DS with DSi features, 3 for DSi only.
    pub fn unit_code(&self) -> u8 {
        self.raw[0x12]
    }
    /// Revision, starting at 0.
    pub fn version(&self) -> u8 {
        self.raw[0x1E]
    }
    /// Offset and size of a processor's main program.
    pub fn program(&self, cpu: Cpu) -> (u32, u32) {
        let at = match cpu {
            Cpu::Arm9 => 0x20,
            Cpu::Arm7 => 0x30,
        };
        (le::u32(&self.raw, at), le::u32(&self.raw, at + 12))
    }
    /// Address a processor starts executing at.
    pub fn entry_address(&self, cpu: Cpu) -> u32 {
        le::u32(&self.raw, if cpu == Cpu::Arm9 { 0x24 } else { 0x34 })
    }
    /// Address a processor's main program is loaded to.
    pub fn ram_address(&self, cpu: Cpu) -> u32 {
        le::u32(&self.raw, if cpu == Cpu::Arm9 { 0x28 } else { 0x38 })
    }
    /// Offset and size of the file name table.
    pub fn fnt(&self) -> (u32, u32) {
        self.pair(0x40)
    }
    /// Offset and size of the file allocation table.
    pub fn fat(&self) -> (u32, u32) {
        self.pair(0x48)
    }
    /// Offset and size of a processor's overlay table.
    pub fn overlays(&self, cpu: Cpu) -> (u32, u32) {
        self.pair(if cpu == Cpu::Arm9 { 0x50 } else { 0x58 })
    }
    /// Offset of the banner, or 0.
    pub fn banner_offset(&self) -> u32 {
        le::u32(&self.raw, 0x68)
    }
    /// Size of the ROM without padding.
    pub fn used_size(&self) -> u32 {
        le::u32(&self.raw, 0x80)
    }
    /// Size of the header area.
    pub fn header_size(&self) -> u32 {
        le::u32(&self.raw, 0x84)
    }
    /// The checksum stored in the header.
    pub fn checksum(&self) -> u16 {
        le::u16(&self.raw, 0x15E)
    }
    /// The checksum the header should have.
    pub fn expected_checksum(&self) -> u16 {
        crc16(&self.raw[..0x15E])
    }
    /// The header's bytes.
    pub fn as_bytes(&self) -> &[u8; 0x200] {
        &self.raw
    }
}
