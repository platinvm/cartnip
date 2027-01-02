//! BCWAV (`CWAV`), a whole sound of the 3DS: PCM or DSP-ADPCM, each channel in one piece.
//!
//! Most of them are found inside a sound archive (`CSAR` or `CWAR`), not alone. The layout is that
//! of [`cartnip-bcstm`](https://docs.rs/cartnip-bcstm) without the blocks: an `INFO` block with
//! the fields of the sound and one entry for each channel, and a `DATA` block with the channels one
//! after the other.
//!
//! [`Bcwav::decode`] returns the sound once; repeating from [`Bcwav::loop_start`] is the caller's
//! part.
//!
//! Compared with vgmstream, on the test files and on 797 files of one game (Pokemon X), where all
//! decode to the same samples. Not checked: a starting history other than zero (vgmstream ignores
//! it) and the loop context; the real files are all one channel of DSP-ADPCM without a loop, so
//! PCM, several channels and loops were only tried on the test files. Not decoded: IMA ADPCM.
//! Big-endian (Wii U) files are refused. The types `Encoding`, `Context` and `Adpcm` are the same
//! as those of `cartnip-bcstm`, written again here so that the crates do not depend on each other.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};
use cartnip_dsp_adpcm::encoded_len;
pub use cartnip_dsp_adpcm::Decoder;

/// How the samples are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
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

/// A sound.
#[derive(Debug, Clone, Copy)]
pub struct Bcwav<B> {
    /// The INFO block.
    info: B,
    /// The contents of the DATA block.
    data: B,
    encoding: Encoding,
    channels: u32,
    rate: u32,
    loop_start: Option<u32>,
    samples: u32,
}

/// Where the channel table starts in INFO.
const TABLE: u64 = 0x1C;

/// A reference is a type, 2 bytes of padding and an offset from some place.
fn reference(src: &impl Bytes, at: u64, from: u64) -> Result<(u16, u64)> {
    let raw: [u8; 8] = src.array_at(at)?;
    let offset = le::u32(&raw, 4);
    if offset == u32::MAX {
        return Err(Error::Invalid("reference"));
    }
    Ok((le::u16(&raw, 0), from + u64::from(offset)))
}

impl<B: Bytes> Format<B> for Bcwav<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"CWAV")?;
        match src.array_at(4)? {
            [0xFF, 0xFE] => {}
            [0xFE, 0xFF] => return Err(Error::Unsupported("big-endian")),
            _ => return Err(Error::Invalid("byte order mark")),
        }
        // The file ends where it says, whatever follows it.
        let src = src.slice(0, src.u32_at(0xC)?.into())?;
        // The blocks of the file: INFO and DATA.
        let (mut info, mut data) = (None, None);
        for i in 0..u64::from(src.u16_at(0x10)?) {
            let raw: [u8; 12] = src.array_at(0x14 + i * 12)?;
            let (slot, magic) = match le::u16(&raw, 0) {
                0x7000 => (&mut info, b"INFO"),
                0x7001 => (&mut data, b"DATA"),
                _ => continue,
            };
            let block = src.slice(le::u32(&raw, 4).into(), le::u32(&raw, 8).into())?;
            block.expect_magic(0, magic)?;
            *slot = Some(block);
        }
        let info = info.ok_or(Error::Invalid("no INFO block"))?;
        let data = data.ok_or(Error::Invalid("no DATA block"))?;

        let head: [u8; 0x14] = info.array_at(8)?;
        let encoding = match head[0] {
            0 => Encoding::Pcm8,
            1 => Encoding::Pcm16,
            2 => Encoding::DspAdpcm,
            3 => Encoding::ImaAdpcm,
            _ => return Err(Error::Invalid("sample encoding")),
        };
        let samples = le::u32(&head, 0xC);
        let loop_start = (head[1] != 0).then_some(le::u32(&head, 8));
        if loop_start.is_some_and(|start| start >= samples) {
            return Err(Error::Invalid("loop starts after the end"));
        }
        // The channel table: a count, then a reference to each channel.
        let channels = info.u32_at(TABLE)?;
        if channels == 0 {
            return Err(Error::Invalid("no channels"));
        }
        info.slice(TABLE + 4, u64::from(channels) * 8)?;
        Ok(Bcwav {
            // The samples are placed relative to the contents of the DATA block.
            data: data.slice_from(8)?,
            encoding,
            channels,
            rate: le::u32(&head, 4),
            loop_start,
            samples,
            info,
        })
    }
}

impl<B: Bytes> Probe<B> for Bcwav<B> {
    fn probe(src: &B) -> Confidence {
        Confidence::from_magic(src, 0, b"CWAV", || Bcwav::parse(src.clone()).is_ok())
    }
}

impl<B: Bytes> Bcwav<B> {
    /// How the samples are stored.
    #[must_use]
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// The number of channels, at least 1.
    #[must_use]
    pub fn channel_count(&self) -> u32 {
        self.channels
    }

    /// Samples per second.
    #[must_use]
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    /// Samples in each channel.
    #[must_use]
    pub fn sample_count(&self) -> u32 {
        self.samples
    }

    /// The sample to go back to after the last one, if the sound loops.
    #[must_use]
    pub fn loop_start(&self) -> Option<u32> {
        self.loop_start
    }

    fn check_channel(&self, channel: u32) -> Result<()> {
        if channel >= self.channels {
            return Err(Error::Invalid("no such channel"));
        }
        Ok(())
    }

    /// The entry of a channel: the offset of its samples in DATA, and the kind and place of its
    /// ADPCM information in INFO.
    fn entry(&self, channel: u32) -> Result<(u64, u16, u64)> {
        self.check_channel(channel)?;
        let (kind, entry) = reference(&self.info, TABLE + 4 + u64::from(channel) * 8, TABLE)?;
        if kind != 0x7100 {
            return Err(Error::Invalid("channel reference"));
        }
        let raw: [u8; 16] = self.info.array_at(entry)?;
        // Files made by other tools have more bits set after the 0x1F.
        if le::u16(&raw, 0) & 0xFF00 != 0x1F00 {
            return Err(Error::Invalid("channel information"));
        }
        let at = entry + u64::from(le::u32(&raw, 0xC));
        Ok((le::u32(&raw, 4).into(), le::u16(&raw, 8), at))
    }

    /// The stored bytes of one channel.
    pub fn channel_data(&self, channel: u32) -> Result<B> {
        let len = self
            .encoding
            .len_of(self.samples)
            .ok_or(Error::Unsupported("IMA ADPCM"))?;
        self.data.slice(self.entry(channel)?.0, len)
    }

    /// The coefficients and decoder states of one channel of a DSP-ADPCM file.
    pub fn adpcm(&self, channel: u32) -> Result<Adpcm> {
        let (_, kind, at) = self.entry(channel)?;
        if self.encoding != Encoding::DspAdpcm {
            return Err(Error::Unsupported("not DSP-ADPCM"));
        }
        if kind != 0x0300 {
            return Err(Error::Invalid("ADPCM information"));
        }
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

    /// Decodes one whole channel to signed 16-bit samples.
    pub fn decode(&self, channel: u32) -> Result<Vec<i16>> {
        self.check_channel(channel)?;
        let samples = self.samples as usize;
        if self.encoding == Encoding::ImaAdpcm {
            return Err(Error::Unsupported("IMA ADPCM"));
        }
        let adpcm = match self.encoding {
            Encoding::DspAdpcm => Some(self.adpcm(channel)?),
            _ => None,
        };
        let stored = self.channel_data(channel)?;
        let data = stored.read_all()?;
        let mut out = Vec::new();
        match adpcm {
            Some(adpcm) => {
                Decoder::new(adpcm.coefs, adpcm.start.history).decode(&data, samples, &mut out)?
            }
            None if self.encoding == Encoding::Pcm8 => {
                out.extend(cartnip_core::pcm::pcm8_to_i16(&data).take(samples))
            }
            None => out.extend(cartnip_core::pcm::pcm16_le(&data).take(samples)),
        }
        Ok(out)
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_bcwav`](BcwavExt::as_bcwav) to any bytes.
    pub trait BcwavExt {
        /// Interprets these bytes as a BCWAV.
        fn as_bcwav -> Bcwav;
    }
}
