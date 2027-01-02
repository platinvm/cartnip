//! Nintendo DS save files.
//!
//! The save memory of a cartridge (EEPROM, FRAM or flash, from 512 bytes to 64 MiB) is saved by emulators
//! and flash cartridges in one of three shapes, which [`Save`] tells apart:
//!
//! * **raw** (`.sav`): the bytes of the memory, and nothing else. A size that is not one of
//!   [`SIZES`] is taken as the data of a smaller memory that was cut short (trimmed): see [`padded_size`]
//!   and [`trimmed_len`];
//! * **DeSmuME** (`.dsv`): the raw data followed by a footer of 122 bytes: a line of text for humans, the
//!   number of bytes written, the size it was padded to, the kind of memory, the size of an address, the
//!   memory size, a version (0) and the cookie `|-DESMUME SAVE-|` ([`Footer`]);
//! * **no$gba** (`.sav`): a header of `NocashGbaBackupMediaSavDataFile`, 0x1A, the text `SRAM` at 0x40, a
//!   method (0: stored, 1: run-length coded) and the sizes, then the data.
//!
//! ```
//! use cartnip_ds_save::{Format, Save, SaveExt};
//!
//! let sav = vec![0xFF; 512];
//! let save = sav.as_save()?;
//! assert_eq!(save.format(), Format::Raw);
//! assert_eq!(save.data()?.len(), 512);
//! # Ok::<(), cartnip_core::Error>(())
//! ```
//!
//! # Limits
//!
//! * A file that is neither of the two with a signature is a raw save, whatever its length (as DeSmuME does),
//!   except for an empty file. A file that has the no$gba signature and then contradicts it is an
//!   error here; DeSmuME would call it raw. [`Save::is_standard_size`] says whether a raw save has the size
//!   of a memory.
//! * The no$gba data are decoded when [`Save::data`] is called, and no more bytes are built than the
//!   stream really gives: a file of 20 bytes can still decode to 64 MiB, which is the largest that is accepted
//!   (the method 1 repeats a byte up to 65535 times).
//! * The text of the DeSmuME footer is not checked, only the cookie and the version, as DeSmuME does. The
//!   footer is read, not written. The padded size in it is not used to cut the data: as in DeSmuME the data are
//!   everything before the footer.
//! * Saves of other emulators (melonDS writes raw, and so do most flash cartridges), Action Replay saves
//!   and the save files of the 3DS are not handled.
//!
//! # What was checked, and what was not
//!
//! Compared with DeSmuME (`src/mc.cpp`, GPL, commit b549f71 of TASEmulators/desmume): the no$gba reader
//! (`readNoGbaSaveInfo`, `hasNoGbaData`, `no_gba_unpackSAV`), `trim` and `pad_up_size` of that file were
//! compiled on their own, with the footer check of `readFooter` written out, into a program that is
//! outside this repository and is not committed. For the files of the fixture script (raw saves of four
//! sizes and two odd ones, DSV files, no$gba files of both methods, including streams that cost two bytes for each byte, the most the coding can, which the script wrote because no other
//! writer was at hand) the kind, the fields and a CRC-32 of the data are the same. So they are for
//! 2808 damaged copies of three small files (a DSV and a no$gba file of each method: every byte set to
//! six values, every length cut), except where DeSmuME takes a file that starts like a no$gba file but
//! is then wrong for a raw save (211 of them), where this crate gives an error, and the file of
//! no bytes and the version of the footer that DeSmuME does not know, which are refused. `pad_up_size`
//! and `trim` were compared on 19 lengths and 391 shapes of data. No real save file was tried (none was
//! at hand), nor one written by no$gba itself, so method 1 is only known from how DeSmuME reads it.
#![no_std]

extern crate alloc;

use alloc::{borrow::Cow, vec::Vec};
use cartnip_core::{le, Bytes, Confidence, Error, Format as Parse, Probe, Result};

/// The sizes of the memories in bytes: 4 kbit and 64 kbit EEPROM, 512 kbit EEPROM or 256 kbit FRAM, 1 Mbit
/// and 2, 4 and 8 Mbit flash, and then up to 512 Mbit, as DeSmuME counts them.
pub const SIZES: [usize; 13] = [
    512,
    8 << 10,
    32 << 10,
    64 << 10,
    256 << 10,
    512 << 10,
    1 << 20,
    2 << 20,
    4 << 20,
    8 << 20,
    16 << 20,
    32 << 20,
    64 << 20,
];

/// The most bytes a save can have: 64 MiB, 512 Mbit.
pub const MAX_SIZE: usize = 64 << 20;

/// The most bytes of packed data that are accepted, the bound DeSmuME uses: a little over the largest save.
/// A stream that wastes more than that (up to two bytes for each byte, and the check below allows it for
/// smaller saves) is refused for a save near 64 MiB, by DeSmuME too.
const MAX_PACKED: u64 = (MAX_SIZE + MAX_SIZE.div_ceil(127) + 1) as u64;

/// The text in front of the fields of the footer of a `.dsv`.
const FOOTER_TEXT: &[u8] =
    b"|<--Snip above here to create a raw sav by excluding this DeSmuME savedata footer:";
const COOKIE: &[u8; 16] = b"|-DESMUME SAVE-|";
/// The size of the footer of a `.dsv` in bytes.
pub const FOOTER_SIZE: usize = FOOTER_TEXT.len() + 40;
const NOGBA_ID: &[u8; 31] = b"NocashGbaBackupMediaSavDataFile";

/// How a save is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Format {
    /// The bytes of the memory.
    Raw,
    /// DeSmuME: the bytes and a footer.
    Dsv,
    /// no$gba.
    NoGba,
}

/// The fields of the footer of a `.dsv`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Footer {
    /// How many bytes the game had written.
    pub written: u32,
    /// The size the data were padded to.
    pub padded: u32,
    /// The kind of memory: 1 EEPROM, 2 EEPROM with a two-byte address, 3 flash, 4 FRAM in the numbering of DeSmuME.
    pub memory: u32,
    /// The bytes of an address sent to the memory.
    pub address_size: u32,
    /// The size of the memory.
    pub size: u32,
}

#[derive(Debug, Clone, Copy)]
enum Info {
    Raw,
    Dsv(Footer),
    NoGba {
        method: u32,
        packed: u64,
        unpacked: u32,
        at: u64,
    },
}

/// A DS save file.
#[derive(Debug, Clone, Copy)]
pub struct Save<B> {
    src: B,
    info: Info,
}

impl<B: Bytes> Parse<B> for Save<B> {
    fn parse(src: B) -> Result<Self> {
        let size = src.size();
        if size == 0 {
            return Err(Error::Invalid("empty save"));
        }
        if size >= FOOTER_SIZE as u64 && src.array_at::<16>(size - 16)? == *COOKIE {
            if src.u32_at(size - 20)? != 0 {
                return Err(Error::Unsupported("footer version"));
            }
            let f: [u8; 20] = src.array_at(size - 40)?;
            let footer = Footer {
                written: le::u32(&f, 0),
                padded: le::u32(&f, 4),
                memory: le::u32(&f, 8),
                address_size: le::u32(&f, 12),
                size: le::u32(&f, 16),
            };
            return Ok(Save {
                src,
                info: Info::Dsv(footer),
            });
        }
        if size >= 0x4C
            && src.array_at::<31>(0)? == *NOGBA_ID
            && src.u8_at(0x1F)? == 0x1A
            && src.array_at::<4>(0x40)? == *b"SRAM"
        {
            let method = src.u32_at(0x44)?;
            let (packed, unpacked, at) = match method {
                0 => {
                    let n = src.u32_at(0x48)?;
                    (n, n, 0x4C)
                }
                1 => (src.u32_at(0x48)?, src.u32_at(0x4C)?, 0x50),
                _ => return Err(Error::Invalid("compression method")),
            };
            let (packed, unpacked) = (u64::from(packed), unpacked);
            if unpacked == 0 || unpacked as usize > MAX_SIZE {
                return Err(Error::Invalid("unpacked size"));
            }
            if method == 1
                && (packed == 0 || packed > MAX_PACKED || packed > u64::from(unpacked) * 2 + 1)
            {
                return Err(Error::Invalid("packed size"));
            }
            if at > size || packed > size - at {
                return Err(Error::OutOfBounds {
                    offset: at,
                    len: packed,
                    size,
                });
            }
            return Ok(Save {
                src,
                info: Info::NoGba {
                    method,
                    packed,
                    unpacked,
                    at,
                },
            });
        }
        Ok(Save {
            src,
            info: Info::Raw,
        })
    }
}

impl<B: Bytes> Probe<B> for Save<B> {
    fn probe(src: &B) -> Confidence {
        match Save::parse(src.clone()) {
            Ok(save) => match save.info {
                Info::Raw => Confidence::unmarked(save.is_standard_size()),
                _ => Confidence::Certain,
            },
            // The signature of no$gba or the cookie of DeSmuME is there, but the rest is not right.
            Err(_)
                if src
                    .array_at::<16>(src.size().saturating_sub(16))
                    .is_ok_and(|c| c == *COOKIE) =>
            {
                Confidence::Likely
            }
            Err(_) if src.array_at::<31>(0).is_ok_and(|c| c == *NOGBA_ID) => Confidence::Likely,
            Err(_) => Confidence::No,
        }
    }
}

impl<B: Bytes> Save<B> {
    /// How the save is stored.
    #[must_use]
    pub fn format(&self) -> Format {
        match self.info {
            Info::Raw => Format::Raw,
            Info::Dsv(_) => Format::Dsv,
            Info::NoGba { .. } => Format::NoGba,
        }
    }

    /// The footer of a `.dsv`.
    #[must_use]
    pub fn footer(&self) -> Option<&Footer> {
        match &self.info {
            Info::Dsv(f) => Some(f),
            _ => None,
        }
    }

    /// The number of bytes of the save data (for no$gba, as the header says: [`data`](Save::data) checks it).
    #[must_use]
    pub fn len(&self) -> u64 {
        match self.info {
            Info::Raw => self.src.size(),
            Info::Dsv(_) => self.src.size() - FOOTER_SIZE as u64,
            Info::NoGba { unpacked, .. } => u64::from(unpacked),
        }
    }

    /// Whether there is no data; never true, as empty files are refused.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether the data have the size of a memory, one of [`SIZES`].
    #[must_use]
    pub fn is_standard_size(&self) -> bool {
        usize::try_from(self.len()).is_ok_and(|n| SIZES.contains(&n))
    }

    /// The save data: borrowed for raw and DeSmuME saves, decoded for no$gba.
    pub fn data(&self) -> Result<Cow<'_, [u8]>> {
        match self.info {
            Info::Raw => self.src.bytes_at(0, self.src.size()),
            Info::Dsv(_) => self.src.bytes_at(0, self.len()),
            Info::NoGba {
                method: 0,
                at,
                unpacked,
                ..
            } => self.src.bytes_at(at, u64::from(unpacked)),
            Info::NoGba {
                at,
                packed,
                unpacked,
                ..
            } => {
                let stream = self.src.bytes_at(at, packed)?;
                unpack(&stream, unpacked as usize).map(Cow::Owned)
            }
        }
    }

    /// The whole file.
    pub fn into_inner(self) -> B {
        self.src
    }
}

/// The run-length coding of no$gba, method 1: a control byte of 0 ends the data; up to 0x7F, that many bytes
/// follow; 0x80 is followed by a 16-bit count and a byte to repeat; above it, the control minus 0x80 is the
/// count of the byte that follows.
fn unpack(stream: &[u8], unpacked: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut at = 0;
    loop {
        let control = *stream.get(at).ok_or(Error::Invalid("data end early"))?;
        at += 1;
        if control == 0 {
            return if out.len() == unpacked {
                Ok(out)
            } else {
                Err(Error::Invalid("unpacked size"))
            };
        }
        let room = unpacked - out.len();
        match control {
            0x80 => {
                let run = stream
                    .get(at..at + 3)
                    .ok_or(Error::Invalid("data end early"))?;
                let count = usize::from(u16::from_le_bytes([run[1], run[2]]));
                if count == 0 || count > room {
                    return Err(Error::Invalid("run length"));
                }
                out.resize(out.len() + count, run[0]);
                at += 3;
            }
            0x81..=0xFF => {
                let count = usize::from(control - 0x80);
                let byte = *stream.get(at).ok_or(Error::Invalid("data end early"))?;
                if count > room {
                    return Err(Error::Invalid("run length"));
                }
                out.resize(out.len() + count, byte);
                at += 1;
            }
            _ => {
                let count = usize::from(control);
                let bytes = stream
                    .get(at..at + count)
                    .ok_or(Error::Invalid("data end early"))?;
                if count > room {
                    return Err(Error::Invalid("run length"));
                }
                out.extend_from_slice(bytes);
                at += count;
            }
        }
    }
}

/// The smallest size in [`SIZES`] that is at least `len`; `None` above 64 MiB.
#[must_use]
pub fn padded_size(len: usize) -> Option<usize> {
    SIZES.into_iter().find(|&size| size >= len)
}

/// How much of `data` is left when the blank bytes at the end are cut off, in steps of 16 counted from the end:
/// the length DeSmuME keeps of a save when it trims it. Data that are all 0xFF, or under 16 bytes, are
/// returned whole, as DeSmuME does.
#[must_use]
pub fn trimmed_len(data: &[u8]) -> usize {
    if data.len() < 16 {
        return data.len();
    }
    let mut end = data.len();
    while end >= 16 {
        if data[end - 16..end].iter().any(|&b| b != 0xFF) {
            return end;
        }
        end -= 16;
    }
    data.len()
}

cartnip_core::ext_trait! {
    /// Adds [`as_save`](SaveExt::as_save) to any bytes.
    pub trait SaveExt {
        /// Interprets these bytes as a DS save file.
        fn as_save -> Save;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn footer_size() {
        assert_eq!(FOOTER_SIZE, 122);
    }

    #[test]
    fn trim_and_pad() {
        assert_eq!(trimmed_len(&[0; 3]), 3);
        assert_eq!(trimmed_len(&[0xFF; 16]), 16);
        let mut d = [0xFF; 48];
        d[0] = 0;
        assert_eq!(trimmed_len(&d), 16);
        d[20] = 1;
        assert_eq!(trimmed_len(&d), 32);
        assert_eq!(padded_size(0), Some(512));
        assert_eq!(padded_size(513), Some(8192));
        assert_eq!(padded_size(64 << 20), Some(64 << 20));
        assert_eq!(padded_size((64 << 20) + 1), None);
    }
}
