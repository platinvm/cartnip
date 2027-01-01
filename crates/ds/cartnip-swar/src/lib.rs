//! SWAR, a collection of DS sound samples.
//!
//! The archive is written by ndspy 4.2.0 and every sample is compared with what ndspy reads back.
//! Not checked: real game archives, and the sizes in the header and the DATA block, which are
//! not used.
#![no_std]

use cartnip_core::{Bytes, Error, Format, Result};
pub use cartnip_swav::{Encoding, Swav};

/// A collection of samples.
#[derive(Debug, Clone, Copy)]
pub struct Swar<B> {
    src: B,
    count: u32,
}

impl<B: Bytes> Format<B> for Swar<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"SWAR")?;
        src.expect_magic(0x10, b"DATA")?;
        let count = src.u32_at(0x38)?;
        src.slice(0x3C, u64::from(count) * 4)?;
        Ok(Swar { src, count })
    }
}

impl<B: Bytes> Swar<B> {
    /// Number of samples.
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are no samples.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// One sample.
    pub fn get(&self, index: usize) -> Result<Swav<B>> {
        if index >= self.len() {
            return Err(Error::Invalid("no such sample"));
        }
        let at = self.src.u32_at(0x3C + index as u64 * 4)?;
        self.src.slice_from(at.into())?.parse_as()
    }
}

impl<B: Bytes> cartnip_core::Probe<B> for Swar<B> {
    fn probe(src: &B) -> cartnip_core::Confidence {
        use cartnip_core::Confidence;
        match Swar::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(_) => Confidence::No,
        }
    }
}

/// Adds [`as_swar`](SwarExt::as_swar) to any bytes.
pub trait SwarExt: Bytes {
    /// Interprets these bytes as a collection of samples.
    #[allow(clippy::wrong_self_convention)]
    fn as_swar(self) -> Result<Swar<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> SwarExt for B {}
