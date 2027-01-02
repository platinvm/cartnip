//! STRM, a DS sound stream: long audio that the game reads from the cartridge while it plays.
//!
//! The samples are 8-bit PCM, 16-bit PCM or IMA ADPCM, for one or two channels. They are stored
//! in blocks, and each block holds that many bytes of the first channel, then of the second. An
//! ADPCM block starts with its own four-byte header, so every block can be decoded alone.
//!
//! Decoded samples are compared with vgmstream r2168, which decodes the synthetic streams that
//! ndspy 4.2.0 writes. Not checked: a real game stream (the three DS games tried have none), a
//! block whose size is not a multiple of four (ndspy pads the blocks of all channels to four
//! bytes, vgmstream does not, and this crate follows vgmstream), a stream with more than two
//! channels, and a stream of one ADPCM block, whose sizes ndspy counts without the four header
//! bytes (it adds them when it reads) and vgmstream counts with them, as this crate does.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};
pub use cartnip_swav::Encoding;

/// A sound stream.
#[derive(Debug, Clone, Copy)]
pub struct Strm<B> {
    data: B,
    encoding: Encoding,
    channels: u8,
    rate: u16,
    loop_start: Option<u32>,
    samples: u32,
    blocks: u32,
    block_len: u32,
    last_len: u32,
}

impl<B: Bytes> Format<B> for Strm<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"STRM")?;
        src.expect_magic(0x10, b"HEAD")?;
        // The data block follows the header block, which is 0x50 bytes long in every file known.
        let head = u64::from(src.u32_at(0x14)?);
        src.expect_magic(0x10 + head, b"DATA")?;
        let raw: [u8; 0x28] = src.array_at(0x18)?;
        let encoding = match raw[0] {
            0 => Encoding::Pcm8,
            1 => Encoding::Pcm16,
            2 => Encoding::Adpcm,
            _ => return Err(Error::Invalid("stream encoding")),
        };
        let channels = raw[2];
        if !(1..=2).contains(&channels) {
            return Err(Error::Invalid("stream channel count"));
        }
        let blocks = le::u32(&raw, 0x14);
        let block_len = le::u32(&raw, 0x18);
        let last_len = le::u32(&raw, 0x20);
        // Blocks without bytes would let a damaged count keep a decoder busy for nothing.
        if blocks > 1 && block_len == 0 {
            return Err(Error::Invalid("empty blocks"));
        }
        let size = match blocks {
            0 => 0,
            n => u64::from(n - 1)
                .checked_mul(u64::from(block_len))
                .and_then(|size| size.checked_add(u64::from(last_len)))
                .and_then(|size| size.checked_mul(u64::from(channels)))
                .ok_or(Error::Invalid("stream larger than any file"))?,
        };
        Ok(Strm {
            data: src.slice(u64::from(le::u32(&raw, 0x10)), size)?,
            encoding,
            channels,
            rate: le::u16(&raw, 4),
            loop_start: (raw[1] != 0).then_some(le::u32(&raw, 8)),
            samples: le::u32(&raw, 0xC),
            blocks,
            block_len,
            last_len,
        })
    }
}

impl<B: Bytes> Probe<B> for Strm<B> {
    fn probe(src: &B) -> Confidence {
        match Strm::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(_) => Confidence::No,
        }
    }
}

impl<B: Bytes> Strm<B> {
    /// How the samples are stored.
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// 1 or 2.
    pub fn channels(&self) -> usize {
        self.channels.into()
    }

    /// Samples per second.
    pub fn sample_rate(&self) -> u16 {
        self.rate
    }

    /// The sample, in each channel, that a loop jumps back to, if it loops.
    pub fn loop_start(&self) -> Option<u32> {
        self.loop_start
    }

    /// The number of samples in each channel, as the header says. [`decode`](Self::decode) gives
    /// no more than that.
    pub fn sample_count(&self) -> u32 {
        self.samples
    }

    /// Number of blocks.
    pub fn block_count(&self) -> usize {
        self.blocks as usize
    }

    /// The stored bytes of one block of one channel.
    pub fn block(&self, channel: usize, index: usize) -> Result<B> {
        if channel >= self.channels() || index >= self.block_count() {
            return Err(Error::Invalid("no such block"));
        }
        let len = if index + 1 == self.block_count() {
            self.last_len
        } else {
            self.block_len
        };
        // Every block but the last has the same size, so the row of the last one starts here.
        let row = index as u64 * u64::from(self.block_len) * u64::from(self.channels);
        self.data
            .slice(row + channel as u64 * u64::from(len), len.into())
    }

    /// Decodes one channel to signed 16-bit samples.
    pub fn decode(&self, channel: usize) -> Result<Vec<i16>> {
        let mut out = Vec::new();
        for index in 0..self.block_count() {
            let block = self.block(channel, index)?;
            let bytes = block.read_all()?;
            match self.encoding {
                Encoding::Pcm8 => out.extend(bytes.iter().map(|&b| i16::from(b as i8) << 8)),
                Encoding::Pcm16 => out.extend(
                    bytes
                        .chunks_exact(2)
                        .map(|b| i16::from_le_bytes([b[0], b[1]])),
                ),
                Encoding::Adpcm => out.extend(cartnip_swav::decode_adpcm(&bytes)),
            }
        }
        // The last block can hold more than the stream plays.
        out.truncate(self.samples as usize);
        Ok(out)
    }
}

/// Adds [`as_strm`](StrmExt::as_strm) to any bytes.
pub trait StrmExt: Bytes {
    /// Interprets these bytes as a sound stream.
    #[allow(clippy::wrong_self_convention)]
    fn as_strm(self) -> Result<Strm<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> StrmExt for B {}
