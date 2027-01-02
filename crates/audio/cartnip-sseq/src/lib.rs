//! SSEQ, a DS music sequence, and the commands that sequences are made of.
//!
//! A sequence is a list of commands for a small virtual player, not a flat list of notes. It has
//! several tracks, which begin where an `OpenTrack` command says, and jumps, calls and loops. This
//! crate decodes one command at a time ([`Sseq::event_at`]) and leaves running them to the caller.
//! [`events`](Sseq::events) walks the bytes from the start, which is right for the first track and
//! the header that opens the others, and stops at the first byte it cannot decode.
//!
//! The commands are compared with ndspy 4.2.0, which writes the synthetic sequence and reads it
//! back, and with the sequences in the SDATs of three DS games (see the tests and the pull
//! request). The command table comes from ndspy, from NitroStudio2's specification and from
//! SSEQPlayer, which agree except where [`Event`] says otherwise. Not checked: that a sequence
//! plays the way the game plays it, the player variables, and the sizes of the `0xA0` and `0xA1`
//! prefixes in front of anything but a note, rest, program change, variable command or one-value
//! command (those are refused).
#![no_std]

use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};

/// A sequence.
#[derive(Debug, Clone, Copy)]
pub struct Sseq<B> {
    data: B,
}

impl<B: Bytes> Format<B> for Sseq<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"SSEQ")?;
        src.expect_magic(0x10, b"DATA")?;
        let head: [u8; 0x1C] = src.array_at(0)?;
        // The file's own size is where the commands end; a smaller source is a cut file.
        let end = u64::from(le::u32(&head, 8));
        let start = u64::from(le::u32(&head, 0x18));
        if start < 0x1C {
            return Err(Error::Invalid("commands start inside the header"));
        }
        let data = src.slice(
            start,
            end.checked_sub(start)
                .ok_or(Error::Invalid("commands start after the file ends"))?,
        )?;
        Ok(Sseq { data })
    }
}

impl<B: Bytes> Probe<B> for Sseq<B> {
    fn probe(src: &B) -> Confidence {
        match Sseq::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(_) => Confidence::No,
        }
    }
}

impl<B: Bytes> Sseq<B> {
    /// The bytes of the commands. Offsets given to [`event_at`](Self::event_at) and found in
    /// [`Event::Jump`] and the like count from their start.
    pub fn data(&self) -> &B {
        &self.data
    }

    /// The command at `offset`, and the offset of the one after it.
    pub fn event_at(&self, offset: u64) -> Result<(Event, u64)> {
        decode_event(&self.data, offset)
    }

    /// Every command from the start, with its offset, until the end or the first bad byte.
    /// That one comes out as an error, and then the iterator is done. Zeros that pad the file
    /// after the last [`Event::End`] are not commands.
    pub fn events(&self) -> Events<'_, B> {
        Events {
            data: &self.data,
            at: 0,
            ended: false,
        }
    }
}

/// The commands of a sequence, in the order they are stored. See [`Sseq::events`].
#[derive(Debug, Clone)]
pub struct Events<'a, B> {
    data: &'a B,
    at: u64,
    ended: bool,
}

impl<B: Bytes> Events<'_, B> {
    fn data_is_zero(&self, left: u64) -> bool {
        self.data
            .bytes_at(self.at, left)
            .is_ok_and(|rest| rest.iter().all(|&b| b == 0))
    }
}

impl<B: Bytes> Iterator for Events<'_, B> {
    type Item = Result<(u64, Event)>;

    fn next(&mut self) -> Option<Self::Item> {
        let left = self.data.size().saturating_sub(self.at);
        // A file is padded to a multiple of four bytes, and zeros after the end of the last track
        // are that padding, not a note.
        if left == 0 || (self.ended && left < 4 && self.data_is_zero(left)) {
            return None;
        }
        let at = self.at;
        match decode_event(self.data, at) {
            Ok((event, next)) => {
                self.at = next;
                self.ended = event == Event::End;
                Some(Ok((at, event)))
            }
            Err(e) => {
                self.at = u64::MAX;
                Some(Err(e))
            }
        }
    }
}

/// What a prefix command changes about the command after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prefix {
    /// `0xA0`: the last value is a random number from `min` to `max`.
    Random {
        /// Smallest value.
        min: i16,
        /// Largest value.
        max: i16,
    },
    /// `0xA1`: the last value is read from this player variable.
    Variable(u8),
}

/// One command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// `0x00..=0x7F`: plays a note. The byte is the pitch. Bit 7 of the velocity is kept in
    /// `velocity`, because its meaning is not known.
    Note {
        /// Key number.
        pitch: u8,
        /// How hard it is struck.
        velocity: u8,
        /// Length in ticks.
        duration: u32,
    },
    /// `0x80`: waits this many ticks.
    Rest(u32),
    /// `0x81`: changes instrument. The value is `bank << 7 | instrument`.
    Program {
        /// Which bank of the sound archive.
        bank: u32,
        /// Which instrument in it.
        instrument: u8,
    },
    /// `0x93`: a track starts at `offset`.
    OpenTrack {
        /// Track number, 0 to 15.
        track: u8,
        /// Where its commands are.
        offset: u32,
    },
    /// `0x94`: continues at `offset`.
    Jump(u32),
    /// `0x95`: continues at `offset` until a [`Return`](Event::Return).
    Call(u32),
    /// `0xA0` and `0xA1`: the command `command` with its last value replaced. `first` is the
    /// value in front of it, if the command has one: the velocity of a note, or the variable
    /// that a `0xB0..=0xBD` command works on. A command that takes a 16-bit value, such as the
    /// tempo, only ever has that value, so the prefix takes its place.
    Prefixed {
        /// What is replaced, and with what.
        prefix: Prefix,
        /// The command byte that follows the prefix.
        command: u8,
        /// The value before the replaced one, if any.
        first: Option<u8>,
    },
    /// `0xA2`: the next command only runs if the flag set by the last comparison is true. It
    /// comes out as a command of its own and the next one is decoded as usual.
    If,
    /// `0xB0..=0xBD`: does `op` on variable `variable` and `value`. The comparisons set the flag
    /// that [`If`](Event::If) reads.
    Variable {
        /// The command byte, which says what to do.
        op: u8,
        /// Which variable.
        variable: u8,
        /// The other operand.
        value: i16,
    },
    /// `0xD4`: the commands up to the matching `0xFC` repeat this many times, or for ever if 0.
    LoopStart(u8),
    /// `0xFC`.
    LoopEnd,
    /// `0xFD`: back to the command after the [`Call`](Event::Call).
    Return,
    /// `0xFE`: the tracks, one bit each, that the sequence uses.
    AllocateTracks(u16),
    /// `0xFF`: the track is over.
    End,
    /// Every other command has one value: pan, volume, transpose, tempo, and so on. The byte is
    /// `0xC0..=0xD6` (without `0xD4`) and `0xE0`, `0xE1` and `0xE3`. The value is as stored, so a signed one such as the
    /// transpose (`0xC3`) is in two's complement. Those three have 16 bits, the
    /// others 8.
    Command {
        /// The command byte.
        command: u8,
        /// Its value.
        value: u16,
    },
}

impl Event {
    /// How many bytes after the command byte the command takes, counting the bytes a duration
    /// or an offset is made of, for commands whose size does not depend on their data.
    fn command_size(command: u8) -> Option<u8> {
        match command {
            0xC0..=0xD6 if command != 0xD4 => Some(1),
            0xE0 | 0xE1 | 0xE3 => Some(2),
            _ => None,
        }
    }
}

/// Reads a variable-length number: seven bits at a time, most significant first, and bit 7 says
/// that another byte follows. It is at most four bytes, which is what the player reads.
fn varlen<B: Bytes>(data: &B, at: &mut u64) -> Result<u32> {
    let mut value = 0;
    for _ in 0..4 {
        let byte = data.u8_at(*at)?;
        *at += 1;
        value = value << 7 | u32::from(byte & 0x7F);
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(Error::Invalid("number is longer than four bytes"))
}

fn u24<B: Bytes>(data: &B, at: u64) -> Result<u32> {
    let raw: [u8; 3] = data.array_at(at)?;
    Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], 0]))
}

/// Decodes the command at `offset` of `data`, which holds the commands of a sequence or the
/// events of a sequence archive, and returns it with the offset of the next one.
pub fn decode_event<B: Bytes>(data: &B, offset: u64) -> Result<(Event, u64)> {
    let command = data.u8_at(offset)?;
    let mut at = offset + 1;
    let event = match command {
        0x00..=0x7F => {
            let velocity = data.u8_at(at)?;
            at += 1;
            Event::Note {
                pitch: command,
                velocity,
                duration: varlen(data, &mut at)?,
            }
        }
        0x80 => Event::Rest(varlen(data, &mut at)?),
        0x81 => {
            let value = varlen(data, &mut at)?;
            Event::Program {
                bank: value >> 7,
                instrument: (value & 0x7F) as u8,
            }
        }
        0x93 => {
            let track = data.u8_at(at)?;
            let offset = u24(data, at + 1)?;
            at += 4;
            Event::OpenTrack { track, offset }
        }
        0x94 | 0x95 => {
            let target = u24(data, at)?;
            at += 3;
            if command == 0x94 {
                Event::Jump(target)
            } else {
                Event::Call(target)
            }
        }
        0xA0 | 0xA1 => {
            let sub = data.u8_at(at)?;
            at += 1;
            let first = match sub {
                0x00..=0x7F | 0xB0..=0xBD => {
                    at += 1;
                    Some(data.u8_at(at - 1)?)
                }
                0x80 | 0x81 => None,
                _ if Event::command_size(sub).is_some() => None,
                _ => {
                    return Err(Error::Invalid(
                        "prefix in front of a command without a value",
                    ))
                }
            };
            let prefix = if command == 0xA0 {
                let raw: [u8; 4] = data.array_at(at)?;
                at += 4;
                Prefix::Random {
                    min: i16::from_le_bytes([raw[0], raw[1]]),
                    max: i16::from_le_bytes([raw[2], raw[3]]),
                }
            } else {
                at += 1;
                Prefix::Variable(data.u8_at(at - 1)?)
            };
            Event::Prefixed {
                prefix,
                command: sub,
                first,
            }
        }
        0xA2 => Event::If,
        0xB0..=0xBD => {
            let raw: [u8; 3] = data.array_at(at)?;
            at += 3;
            Event::Variable {
                op: command,
                variable: raw[0],
                value: i16::from_le_bytes([raw[1], raw[2]]),
            }
        }
        0xD4 => {
            at += 1;
            Event::LoopStart(data.u8_at(at - 1)?)
        }
        0xFC => Event::LoopEnd,
        0xFD => Event::Return,
        0xFE => {
            at += 2;
            Event::AllocateTracks(data.u16_at(at - 2)?)
        }
        0xFF => Event::End,
        _ => match Event::command_size(command) {
            Some(1) => {
                at += 1;
                Event::Command {
                    command,
                    value: data.u8_at(at - 1)?.into(),
                }
            }
            Some(_) => {
                at += 2;
                Event::Command {
                    command,
                    value: data.u16_at(at - 2)?,
                }
            }
            None => return Err(Error::Invalid("unknown sequence command")),
        },
    };
    Ok((event, at))
}

/// Adds [`as_sseq`](SseqExt::as_sseq) to any bytes.
pub trait SseqExt: Bytes {
    /// Interprets these bytes as a sequence.
    #[allow(clippy::wrong_self_convention)]
    fn as_sseq(self) -> Result<Sseq<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> SseqExt for B {}
