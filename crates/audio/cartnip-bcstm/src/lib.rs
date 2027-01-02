//! BCSTM (`CSTM`), the streamed audio of the 3DS: PCM or DSP-ADPCM, in blocks.
//!
//! Each block holds a stretch of every channel in turn, so a long file can be played without
//! reading all of it.
//!
//! [`Bcstm::decode`] returns the sound once; repeating from [`Bcstm::loop_start`] is the
//! caller's part.
//!
//! Compared with vgmstream, and for DSP-ADPCM without fractions also with ffmpeg. Not checked:
//! real game files, a starting history other than zero (vgmstream ignores it), and the loop
//! context. Not read: track information (volume and pan), and region (`REGN`) and prefetch
//! blocks. Not decoded: IMA ADPCM. Big-endian files are refused, as are the Camelot games' files
//! that hide another codec behind the DSP-ADPCM number.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};
pub use cartnip_dsp_adpcm::Decoder;
use cartnip_dsp_adpcm::{encoded_len, FRAME_SAMPLES};

/// How the samples are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Encoding {
    /// Signed 8-bit.
    Pcm8,
    /// Signed 16-bit.
    Pcm16,
    /// 4 bits per sample, see `cartnip-dsp-adpcm`.
    DspAdpcm,
    /// IMA ADPCM, which is not decoded.
    ImaAdpcm,
}

impl Encoding {
    /// Bytes that `samples` samples of one channel take, where that is known.
    fn len_of(self, samples: u32) -> Option<u64> {
        match self {
            Encoding::Pcm8 => Some(samples.into()),
            Encoding::Pcm16 => Some(u64::from(samples) * 2),
            Encoding::DspAdpcm => Some(encoded_len(samples.into())),
            Encoding::ImaAdpcm => None,
        }
    }
}

/// The state of a DSP-ADPCM decoder at one point of a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Context {
    /// The first byte of the frame there.
    pub predictor_scale: u8,
    /// The sample before that point, then the one before it.
    pub history: [i16; 2],
}

/// What is needed to decode one DSP-ADPCM channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Adpcm {
    /// 8 pairs of coefficients.
    pub coefs: [i16; 16],
    /// The state at the first sample.
    pub start: Context,
    /// The state at the sample the stream loops back to.
    pub loop_start: Context,
}

/// A streamed sound.
#[derive(Debug, Clone, Copy)]
pub struct Bcstm<B> {
    info: B,
    seek: Option<B>,
    data: B,
    encoding: Encoding,
    channels: u8,
    rate: u32,
    loop_start: Option<u32>,
    samples: u32,
    blocks: u32,
    block_len: u32,
    block_samples: u32,
    last_len: u32,
    last_samples: u32,
    last_stride: u32,
    seek_interval: u32,
}

/// A reference is a type, 2 bytes of padding and an offset from some place.
fn reference(src: &impl Bytes, at: u64, kind: u16, from: u64) -> Result<u64> {
    let raw: [u8; 8] = src.array_at(at)?;
    let offset = le::u32(&raw, 4);
    if le::u16(&raw, 0) != kind || offset == u32::MAX {
        return Err(Error::Invalid("BCSTM reference"));
    }
    Ok(from + u64::from(offset))
}

impl<B: Bytes> Format<B> for Bcstm<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"CSTM")?;
        if src.array_at(4)? != [0xFF, 0xFE] {
            return Err(Error::Unsupported("BCSTM byte order"));
        }
        // The blocks of the file: INFO, SEEK and DATA.
        let (mut info, mut seek, mut data) = (None, None, None);
        for i in 0..u64::from(src.u16_at(0x10)?) {
            let raw: [u8; 12] = src.array_at(0x14 + i * 12)?;
            let (slot, magic) = match le::u16(&raw, 0) {
                0x4000 => (&mut info, b"INFO"),
                0x4001 => (&mut seek, b"SEEK"),
                0x4002 => (&mut data, b"DATA"),
                _ => continue,
            };
            let block = src.slice(le::u32(&raw, 4).into(), le::u32(&raw, 8).into())?;
            block.expect_magic(0, magic)?;
            *slot = Some(block);
        }
        let info = info.ok_or(Error::Invalid("BCSTM has no INFO block"))?;
        let data = data.ok_or(Error::Invalid("BCSTM has no DATA block"))?;

        let at = reference(&info, 8, 0x4100, 8)?;
        let head: [u8; 0x38] = info.array_at(at)?;
        let encoding = match head[0] {
            0 => Encoding::Pcm8,
            1 => Encoding::Pcm16,
            2 => Encoding::DspAdpcm,
            3 => Encoding::ImaAdpcm,
            _ => return Err(Error::Invalid("BCSTM sample encoding")),
        };
        let channels = head[2];
        let word = |at| le::u32(&head, at);
        let (samples, blocks) = (word(0xC), word(0x10));
        let (block_len, block_samples) = (word(0x14), word(0x18));
        let (last_len, last_samples, last_stride) = (word(0x1C), word(0x20), word(0x24));
        if channels == 0 || blocks == 0 || block_len == 0 || block_samples == 0 {
            return Err(Error::Invalid("BCSTM has an empty channel or block"));
        }
        let fits = |count, len: u32| encoding.len_of(count).map_or(true, |n| n <= len.into());
        if !fits(block_samples, block_len)
            || !fits(last_samples, last_len)
            || last_len > last_stride
        {
            return Err(Error::Invalid("BCSTM samples do not fit their block"));
        }
        let total = u64::from(blocks - 1) * u64::from(block_samples) + u64::from(last_samples);
        if total != u64::from(samples) {
            return Err(Error::Invalid("BCSTM sample count"));
        }
        // Frames must not straddle blocks.
        if encoding == Encoding::DspAdpcm && blocks > 1 && block_samples % FRAME_SAMPLES as u32 != 0
        {
            return Err(Error::Invalid("BCSTM block ends inside a frame"));
        }
        let loop_start = (head[1] != 0).then_some(word(8));
        if loop_start.is_some_and(|start| start >= samples) {
            return Err(Error::Invalid("BCSTM loop starts after the end"));
        }

        // The samples are placed relative to the contents of the DATA block.
        let start = reference(&info, at + 0x30, 0x1F00, 8)?;
        let len = (u64::from(blocks - 1) * u64::from(block_len) + u64::from(last_stride))
            .checked_mul(channels.into())
            .ok_or(Error::Invalid("BCSTM data size"))?;
        Ok(Bcstm {
            data: data.slice(start, len)?,
            encoding,
            channels,
            rate: word(4),
            loop_start,
            samples,
            blocks,
            block_len,
            block_samples,
            last_len,
            last_samples,
            last_stride,
            seek_interval: word(0x2C),
            info,
            seek,
        })
    }
}

impl<B: Bytes> Probe<B> for Bcstm<B> {
    fn probe(src: &B) -> Confidence {
        match Bcstm::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(_) if src.expect_magic(0, b"CSTM").is_ok() => Confidence::Likely,
            Err(_) => Confidence::No,
        }
    }
}

impl<B: Bytes> Bcstm<B> {
    /// How the samples are stored.
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// The number of channels, at least 1.
    pub fn channel_count(&self) -> u8 {
        self.channels
    }

    /// Samples per second.
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    /// Samples in each channel.
    pub fn sample_count(&self) -> u32 {
        self.samples
    }

    /// The sample to go back to after the last one, if the sound loops.
    pub fn loop_start(&self) -> Option<u32> {
        self.loop_start
    }

    /// The number of blocks.
    pub fn block_count(&self) -> u32 {
        self.blocks
    }

    /// Samples of one channel in every block but the last.
    pub fn samples_per_block(&self) -> u32 {
        self.block_samples
    }

    /// Samples of one channel in this block.
    pub fn samples_in_block(&self, block: u32) -> Result<u32> {
        if block >= self.blocks {
            return Err(Error::Invalid("no such block"));
        }
        Ok(if block == self.blocks - 1 {
            self.last_samples
        } else {
            self.block_samples
        })
    }

    fn check_channel(&self, channel: u8) -> Result<()> {
        if channel >= self.channels {
            return Err(Error::Invalid("no such channel"));
        }
        Ok(())
    }

    /// The stored bytes of one channel in one block, without padding.
    pub fn block(&self, block: u32, channel: u8) -> Result<B> {
        self.check_channel(channel)?;
        self.samples_in_block(block)?;
        let (len, stride) = if block == self.blocks - 1 {
            (self.last_len, self.last_stride)
        } else {
            (self.block_len, self.block_len)
        };
        let before = u64::from(block) * u64::from(self.block_len) * u64::from(self.channels);
        let at = before + u64::from(channel) * u64::from(stride);
        self.data.slice(at, len.into())
    }

    /// The coefficients and decoder states of one channel of a DSP-ADPCM file.
    pub fn adpcm(&self, channel: u8) -> Result<Adpcm> {
        self.check_channel(channel)?;
        if self.encoding != Encoding::DspAdpcm {
            return Err(Error::Unsupported("not DSP-ADPCM"));
        }
        // A table of references to channel entries, each of which refers to its ADPCM data.
        let table = reference(&self.info, 0x18, 0x0101, 8)?;
        if u32::from(channel) >= self.info.u32_at(table)? {
            return Err(Error::Invalid("BCSTM channel table is too short"));
        }
        let entry = reference(
            &self.info,
            table + 4 + u64::from(channel) * 8,
            0x4102,
            table,
        )?;
        let at = reference(&self.info, entry, 0x0300, entry)?;
        let raw: [u8; 44] = self.info.array_at(at)?;
        let value = |at| le::u16(&raw, at) as i16;
        let context = |at: usize| Context {
            predictor_scale: raw[at],
            history: [value(at + 2), value(at + 4)],
        };
        Ok(Adpcm {
            coefs: core::array::from_fn(|i| value(i * 2)),
            start: context(32),
            loop_start: context(38),
        })
    }

    /// The history at the start of a block, from the SEEK block. With it, decoding can start at
    /// any block: `Decoder::new(adpcm.coefs, history)`.
    pub fn seek_history(&self, block: u32, channel: u8) -> Result<[i16; 2]> {
        self.check_channel(channel)?;
        self.samples_in_block(block)?;
        let seek = self.seek.as_ref().ok_or(Error::Invalid("no SEEK block"))?;
        if self.seek_interval != self.block_samples {
            return Err(Error::Unsupported(
                "SEEK entries that are not one per block",
            ));
        }
        let index = u64::from(block) * u64::from(self.channels) + u64::from(channel);
        let raw: [u8; 4] = seek.array_at(8 + index * 4)?;
        Ok([le::u16(&raw, 0) as i16, le::u16(&raw, 2) as i16])
    }

    /// Decodes one whole channel to signed 16-bit samples.
    pub fn decode(&self, channel: u8) -> Result<Vec<i16>> {
        self.check_channel(channel)?;
        let mut decoder = match self.encoding {
            Encoding::DspAdpcm => {
                let adpcm = self.adpcm(channel)?;
                Some(Decoder::new(adpcm.coefs, adpcm.start.history))
            }
            Encoding::ImaAdpcm => return Err(Error::Unsupported("IMA ADPCM")),
            Encoding::Pcm8 | Encoding::Pcm16 => None,
        };
        let mut out = Vec::new();
        for block in 0..self.blocks {
            let samples = self.samples_in_block(block)? as usize;
            let stored = self.block(block, channel)?;
            let data = stored.read_all()?;
            match &mut decoder {
                Some(decoder) => decoder.decode(&data, samples, &mut out)?,
                None if self.encoding == Encoding::Pcm8 => {
                    out.extend(data.iter().take(samples).map(|&b| i16::from(b as i8) << 8))
                }
                None => out.extend(
                    data.chunks_exact(2)
                        .take(samples)
                        .map(|b| i16::from_le_bytes([b[0], b[1]])),
                ),
            }
        }
        Ok(out)
    }
}

/// Adds [`as_bcstm`](BcstmExt::as_bcstm) to any bytes.
pub trait BcstmExt: Bytes {
    /// Interprets these bytes as a BCSTM.
    #[allow(clippy::wrong_self_convention)]
    fn as_bcstm(self) -> Result<Bcstm<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> BcstmExt for B {}
