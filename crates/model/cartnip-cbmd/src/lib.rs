//! CBMD, the banner of a 3DS application (the `banner` file of its ExeFS): the 3D model shown on the
//! Home Menu, and its jingle.
//!
//! The file is a 0x88-byte header, the models, and the sound. The header has the magic number, a
//! word that is zero in every file seen, 31 offsets of models (`CGFX`; 0 where there is none) and the
//! offset of the sound (`CWAV`), which goes to the end of the file. The models are LZ11-compressed,
//! and each goes to the next one (or to the sound); [`Cbmd::model`] gives those bytes, and
//! decompressing them and reading the `CGFX` and the `CWAV` is for the crates of those formats.
//!
//! Compared with the `CBanner` class of 3dstool (`3dstool -x`, commit 3771ae9): the bytes of the
//! sound and, once decompressed with LZ11, of every model; this also holds for the banner of a real
//! game (Pokemon X), the only one seen, whose models are in slots 0, 9 and 15. Which slot belongs to
//! which language is not decided here. Not checked: any banner other than that one, and the meaning
//! of the zero word (3dstool only notes it when it is not zero).
#![no_std]

use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};

/// The size of the header, and the offset of the first model.
const HEADER: u32 = 0x88;

/// The number of slots for models.
pub const SLOTS: usize = 31;

/// A banner.
#[derive(Debug, Clone, Copy)]
pub struct Cbmd<B> {
    src: B,
    models: [u32; SLOTS],
    sound: u32,
}

impl<B: Bytes> Format<B> for Cbmd<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"CBMD")?;
        let raw: [u8; HEADER as usize] = src.array_at(0)?;
        let sound = le::u32(&raw, 0x84);
        let len = src.size();
        if sound < HEADER || u64::from(sound) > len {
            return Err(Error::Invalid("sound offset"));
        }
        let models: [u32; SLOTS] = core::array::from_fn(|i| le::u32(&raw, 8 + i * 4));
        // Models are between the header and the sound.
        if models
            .iter()
            .any(|&at| at != 0 && !(HEADER..sound).contains(&at))
        {
            return Err(Error::Invalid("model offset"));
        }
        Ok(Cbmd { src, models, sound })
    }
}

impl<B: Bytes> Probe<B> for Cbmd<B> {
    fn probe(src: &B) -> Confidence {
        Confidence::from_magic(src, 0, b"CBMD", || Cbmd::parse(src.clone()).is_ok())
    }
}

impl<B: Bytes> Cbmd<B> {
    /// The slots that have a model.
    pub fn slots(&self) -> impl Iterator<Item = usize> + '_ {
        (0..SLOTS).filter(|&i| self.models[i] != 0)
    }

    /// The compressed model in a slot, up to the next model or the sound: `None` if it has none.
    pub fn model(&self, slot: usize) -> Result<Option<B>> {
        let at = *self
            .models
            .get(slot)
            .ok_or(Error::Invalid("no such slot"))?;
        if at == 0 {
            return Ok(None);
        }
        let end = self
            .models
            .iter()
            .copied()
            .filter(|&other| other > at)
            .min()
            .unwrap_or(self.sound);
        self.src.slice(at.into(), u64::from(end - at)).map(Some)
    }

    /// The sound, the bytes of a `CWAV`, or `None` if the file ends where it would start.
    pub fn sound(&self) -> Result<Option<B>> {
        let len = self.src.size();
        if u64::from(self.sound) == len {
            return Ok(None);
        }
        self.src
            .slice(self.sound.into(), len - u64::from(self.sound))
            .map(Some)
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_cbmd`](CbmdExt::as_cbmd) to any bytes.
    pub trait CbmdExt {
        /// Interprets these bytes as a CBMD.
        fn as_cbmd -> Cbmd;
    }
}
