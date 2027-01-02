//! SBNK, a DS instrument bank: what a sequence's program change picks.
//!
//! An instrument is one note definition, one for each pitch in a range, or up to eight for
//! stretches of pitches. A note definition names a sample in one of the wave archives that the
//! sound archive lists for the bank, or a square wave or noise channel of the DS.
//!
//! The layout is compared with ndspy 4.2.0, which writes the synthetic banks and reads them back,
//! and with every instrument in the banks of three DS games (see the pull request). Not checked:
//! the instrument types 4 and 5, which no file uses, the unused bytes of a record, and which wave
//! archives a bank uses (the sound archive says).
#![no_std]

use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};

/// One note definition: what plays, and how its envelope goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Note {
    /// 1 for a sample, 2 for a square wave, 3 for noise, and 4 or 5 for the other single-note
    /// types that the player knows.
    pub kind: u16,
    /// Which sample of the wave archive plays, or for a square wave, the duty cycle (0 to 7).
    pub wave: u16,
    /// Which of the bank's wave archives (0 to 3) holds the sample.
    pub wave_archive: u16,
    /// The pitch the sample sounds at as recorded.
    pub pitch: u8,
    /// Envelope attack rate.
    pub attack: u8,
    /// Envelope decay rate.
    pub decay: u8,
    /// Envelope sustain level.
    pub sustain: u8,
    /// Envelope release rate.
    pub release: u8,
    /// Stereo position, 64 in the middle.
    pub pan: u8,
}

impl Note {
    /// The ten bytes that follow the type.
    fn read(kind: u16, raw: &[u8; 10]) -> Note {
        Note {
            kind,
            wave: le::u16(raw, 0),
            wave_archive: le::u16(raw, 2),
            pitch: raw[4],
            attack: raw[5],
            decay: raw[6],
            sustain: raw[7],
            release: raw[8],
            pan: raw[9],
        }
    }

    /// Twelve bytes: the type, then the rest.
    fn read_with_kind<B: Bytes>(src: &B, at: u64) -> Result<Note> {
        let raw: [u8; 12] = src.array_at(at)?;
        let mut rest = [0; 10];
        rest.copy_from_slice(&raw[2..]);
        Ok(Note::read(le::u16(&raw, 0), &rest))
    }
}

/// One note definition for each pitch from `first` to `last`.
#[derive(Debug, Clone, Copy)]
pub struct Range<B> {
    first: u8,
    last: u8,
    notes: B,
}

impl<B: Bytes> Range<B> {
    /// The lowest pitch.
    pub fn first(&self) -> u8 {
        self.first
    }

    /// The highest pitch.
    pub fn last(&self) -> u8 {
        self.last
    }

    /// The note definition for a pitch, or `None` outside the range.
    pub fn get(&self, pitch: u8) -> Result<Option<Note>> {
        if pitch < self.first || pitch > self.last {
            return Ok(None);
        }
        Note::read_with_kind(&self.notes, u64::from(pitch - self.first) * 12).map(Some)
    }
}

/// A stretch of pitches, and what plays for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    /// The highest pitch of the stretch. It starts after the one before's.
    pub last_pitch: u8,
    /// What plays.
    pub note: Note,
}

/// Up to eight stretches of pitches, each with a note definition.
#[derive(Debug, Clone, Copy)]
pub struct Regional {
    regions: [Option<Region>; 8],
    count: usize,
}

impl Regional {
    /// The regions, in order of pitch.
    pub fn regions(&self) -> impl Iterator<Item = Region> + '_ {
        self.regions[..self.count].iter().flatten().copied()
    }

    /// The note definition for a pitch, or `None` above the last region.
    pub fn get(&self, pitch: u8) -> Option<Note> {
        self.regions()
            .find(|region| pitch <= region.last_pitch)
            .map(|region| region.note)
    }
}

/// An instrument.
#[derive(Debug, Clone, Copy)]
pub enum Instrument<B> {
    /// The same note for every pitch (types 1 to 5).
    Single(Note),
    /// A note for each pitch in a range (type 16).
    Range(Range<B>),
    /// A note for each of up to eight stretches of pitches (type 17).
    Regional(Regional),
}

/// A bank of instruments.
#[derive(Debug, Clone, Copy)]
pub struct Sbnk<B> {
    src: B,
    count: u32,
}

impl<B: Bytes> Format<B> for Sbnk<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"SBNK")?;
        src.expect_magic(0x10, b"DATA")?;
        let count = src.u32_at(0x38)?;
        // The records follow; a damaged count would otherwise promise billions of instruments.
        src.slice(0x3C, u64::from(count) * 4)?;
        Ok(Sbnk { src, count })
    }
}

impl<B: Bytes> Probe<B> for Sbnk<B> {
    fn probe(src: &B) -> Confidence {
        match Sbnk::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(_) => Confidence::No,
        }
    }
}

impl<B: Bytes> Sbnk<B> {
    /// Number of instrument slots. Some are empty.
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are no slots.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// One instrument, or `None` for an empty slot.
    pub fn get(&self, index: usize) -> Result<Option<Instrument<B>>> {
        if index >= self.len() {
            return Err(Error::Invalid("no such instrument"));
        }
        let record: [u8; 4] = self.src.array_at(0x3C + index as u64 * 4)?;
        let at = u64::from(le::u16(&record, 1));
        Ok(Some(match record[0] {
            0 => return Ok(None),
            kind @ 1..=5 => {
                let raw: [u8; 10] = self.src.array_at(at)?;
                Instrument::Single(Note::read(kind.into(), &raw))
            }
            16 => {
                let [first, last]: [u8; 2] = self.src.array_at(at)?;
                if first > last || last > 127 {
                    return Err(Error::Invalid("instrument pitches run backwards"));
                }
                let len = u64::from(last - first) + 1;
                Instrument::Range(Range {
                    first,
                    last,
                    notes: self.src.slice(at + 2, len * 12)?,
                })
            }
            17 => {
                let ends: [u8; 8] = self.src.array_at(at)?;
                let mut regions = [None; 8];
                let mut count = 0;
                for (i, &last_pitch) in ends.iter().enumerate() {
                    // A zero ends the list, except as the first end, which is a stretch of one.
                    if last_pitch == 0 && i != 0 {
                        break;
                    }
                    let note = Note::read_with_kind(&self.src, at + 8 + i as u64 * 12)?;
                    regions[i] = Some(Region { last_pitch, note });
                    count += 1;
                }
                Instrument::Regional(Regional { regions, count })
            }
            _ => return Err(Error::Invalid("instrument type")),
        }))
    }
}

/// Adds [`as_sbnk`](SbnkExt::as_sbnk) to any bytes.
pub trait SbnkExt: Bytes {
    /// Interprets these bytes as an instrument bank.
    #[allow(clippy::wrong_self_convention)]
    fn as_sbnk(self) -> Result<Sbnk<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> SbnkExt for B {}
