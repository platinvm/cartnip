//! SSAR, a DS sequence archive: many short sequences, usually sound effects, sharing one block of
//! commands.
//!
//! The commands are the ones of `cartnip-sseq`, and are decoded by it. Each sequence in the table
//! says where its first command is, and which bank, volume and player it uses.
//!
//! The table and the commands are compared with ndspy 4.2.0, which reads the synthetic archive.
//! Not checked: real game archives (the three DS games tried have none), and the two unused bytes
//! of each record.
#![no_std]

use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};
pub use cartnip_sseq::{Event, Prefix};

/// One sequence of an archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sequence {
    /// Where its first command is, in [`Ssar::data`]. `None` if the slot is not used.
    pub start: Option<u32>,
    /// Which instrument bank it plays with.
    pub bank: u16,
    /// Volume.
    pub volume: u8,
    /// Channel pressure.
    pub channel_pressure: u8,
    /// Polyphonic pressure.
    pub polyphonic_pressure: u8,
    /// Which player it is played by.
    pub player: u8,
}

/// A sequence archive.
#[derive(Debug, Clone, Copy)]
pub struct Ssar<B> {
    src: B,
    data: B,
    count: u32,
}

impl<B: Bytes> Format<B> for Ssar<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"SSAR")?;
        src.expect_magic(0x10, b"DATA")?;
        let head: [u8; 0x20] = src.array_at(0)?;
        let count = le::u32(&head, 0x1C);
        // The table follows; a damaged count would otherwise promise billions of sequences.
        let table_end = 0x20 + u64::from(count) * 12;
        src.slice(0x20, u64::from(count) * 12)?;
        // The commands run from where the block says to the end given in the file header.
        let start = u64::from(le::u32(&head, 0x18));
        let end = u64::from(le::u32(&head, 8));
        if start < table_end {
            return Err(Error::Invalid("commands start inside the table"));
        }
        let data = src.slice(
            start,
            end.checked_sub(start)
                .ok_or(Error::Invalid("commands start after the file ends"))?,
        )?;
        Ok(Ssar { src, data, count })
    }
}

impl<B: Bytes> Probe<B> for Ssar<B> {
    fn probe(src: &B) -> Confidence {
        match Ssar::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(_) => Confidence::No,
        }
    }
}

impl<B: Bytes> Ssar<B> {
    /// Number of sequences, used or not.
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are no sequences.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The bytes of all the commands. Offsets count from their start.
    pub fn data(&self) -> &B {
        &self.data
    }

    /// One sequence's table entry.
    pub fn get(&self, index: usize) -> Result<Sequence> {
        if index >= self.len() {
            return Err(Error::Invalid("no such sequence"));
        }
        let raw: [u8; 10] = self.src.array_at(0x20 + index as u64 * 12)?;
        let start = le::u32(&raw, 0) as i32;
        Ok(Sequence {
            // An offset of -1 marks a slot with nothing in it.
            start: match start {
                -1 => None,
                _ => Some(u32::try_from(start).map_err(|_| Error::Invalid("negative offset"))?),
            },
            bank: le::u16(&raw, 4),
            volume: raw[6],
            channel_pressure: raw[7],
            polyphonic_pressure: raw[8],
            player: raw[9],
        })
    }

    /// The command at `offset` of [`data`](Self::data), and the offset of the one after it.
    pub fn event_at(&self, offset: u64) -> Result<(Event, u64)> {
        cartnip_sseq::decode_event(&self.data, offset)
    }

    /// The commands from `offset` on, with their offsets, until the end of the data or the first
    /// bad byte, which comes out as an error. A sequence runs to its [`Event::End`], and the
    /// tracks it opens follow, so callers stop there, or when they have what they need.
    pub fn events(&self, offset: u64) -> Events<'_, B> {
        Events {
            ssar: self,
            at: offset,
        }
    }
}

/// The commands of an archive from some offset on. See [`Ssar::events`].
#[derive(Debug, Clone)]
pub struct Events<'a, B> {
    ssar: &'a Ssar<B>,
    at: u64,
}

impl<B: Bytes> Iterator for Events<'_, B> {
    type Item = Result<(u64, Event)>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.at >= self.ssar.data.size() {
            return None;
        }
        let at = self.at;
        match self.ssar.event_at(at) {
            Ok((event, next)) => {
                self.at = next;
                Some(Ok((at, event)))
            }
            Err(e) => {
                self.at = u64::MAX;
                Some(Err(e))
            }
        }
    }
}

/// Adds [`as_ssar`](SsarExt::as_ssar) to any bytes.
pub trait SsarExt: Bytes {
    /// Interprets these bytes as a sequence archive.
    #[allow(clippy::wrong_self_convention)]
    fn as_ssar(self) -> Result<Ssar<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> SsarExt for B {}
