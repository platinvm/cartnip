//! MSBT (`MsgStdBn`), the message texts of Nintendo's LMS (Layout Message Studio) that 3DS, Wii U and Switch
//! games show in dialogs and menus.
//!
//! The file is a 0x20-byte header and sections of four letters, a size and a body, each padded to 16
//! bytes. The ones read here:
//!
//! * `TXT2`, the messages ([`Msbt::messages`]), as raw bytes in the encoding of the file, which
//!   [`Msbt::parts`] turns into characters and tags;
//! * `LBL1`, the labels of the messages ([`Msbt::labels`]): names in a table of hash slots, each with the
//!   index of its message. `NLI1` ([`Msbt::number_labels`]) gives numbers instead of names;
//! * `ATR1` ([`Msbt::attributes`]), a record of fixed size for each message, whose meaning the project
//!   file (MSBP) defines, and `ATO1` and `TSY1`, lists of words ([`Msbt::section`] and [`Words`]): the offsets
//!   of the attributes and the style of each message.
//!
//! Any other section is there with [`Msbt::sections`]. Both byte orders and the three encodings
//! (UTF-8, UTF-16, UTF-32) are read, in versions 3 and 4.
//!
//! # Limits
//!
//! * The messages must be in order (each offset at or after the one before, checked over the whole table when
//!   [`Msbt::messages`] is called), as every writer has them:
//!   that keeps the bytes that any walk over them reads in proportion to the size of the file. The same
//!   goes for the labels of `LBL1`, whose groups must be in order and not overlap.
//! * The text of a message ends at its first zero unit that is not inside a tag (a tag's group and index
//!   can be zero), or at the start of the next message.
//! * Tags are read as a group, an index and parameters, without knowing what they mean: that is
//!   in the project (MSBP) or in the game.
//!
//! # What was checked, and what was not
//!
//! Files written by PylibMS 6.1.8 (MIT) in both byte orders, all three encodings, versions 3 and 4, with
//! `LBL1` and with `NLI1`, attributes and styles, tags, surrogate pairs, empty messages, 300 labels in 31
//! slots and a section of an unknown kind, were read by PylibMS and by this crate, and the labels,
//! texts, tags, attributes and styles are the same. The ones with UTF-16 text and
//! no tags in little endian were also read by pymsbt 1.0.2, which gave the same labels and texts. Every byte
//! of them was damaged and every length cut, and pairs of extreme words were set together: the result is an
//! error or a value, never a panic, and messages and labels that overlap are refused.
//!
//! Not checked: any real game file (none was available: no 3DS, Wii U or Switch game was at hand for
//! this), files written by anything other than PylibMS, and the hash of labels against a game's own tool
//! (it is the one in PylibMS and the documentation of the format).
#![no_std]

use cartnip_core::{be, le, Bytes, Error, Format, Result};

/// The size of the header, where the sections start.
const HEADER: u64 = 0x20;

/// The encoding of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Encoding {
    /// One byte for the characters of ASCII, up to four for the others.
    Utf8,
    /// Two bytes, four for a surrogate pair.
    Utf16,
    /// Four bytes.
    Utf32,
}

impl Encoding {
    /// The size of a code unit: 1, 2 or 4.
    #[must_use]
    pub fn width(self) -> usize {
        match self {
            Encoding::Utf8 => 1,
            Encoding::Utf16 => 2,
            Encoding::Utf32 => 4,
        }
    }
}

/// An MSBT file.
#[derive(Debug, Clone, Copy)]
pub struct Msbt<B> {
    src: B,
    big: bool,
    encoding: Encoding,
    version: u8,
    count: u16,
}

impl<B: Bytes> Format<B> for Msbt<B> {
    fn parse(src: B) -> Result<Self> {
        let header: [u8; 0x20] = src.array_at(0)?;
        if &header[..8] != b"MsgStdBn" {
            return Err(Error::BadMagic {
                expected: *b"MsgS",
                found: [header[0], header[1], header[2], header[3]],
            });
        }
        let big = match [header[8], header[9]] {
            [0xFF, 0xFE] => false,
            [0xFE, 0xFF] => true,
            _ => return Err(Error::Invalid("byte order")),
        };
        let encoding = match header[0xC] {
            0 => Encoding::Utf8,
            1 => Encoding::Utf16,
            2 => Encoding::Utf32,
            _ => return Err(Error::Invalid("encoding")),
        };
        let version = header[0xD];
        if !matches!(version, 3 | 4) {
            return Err(Error::Invalid("version"));
        }
        let (count, size) = if big {
            (be::u16(&header, 0xE), be::u32(&header, 0x12))
        } else {
            (le::u16(&header, 0xE), le::u32(&header, 0x12))
        };
        if u64::from(size) < HEADER {
            return Err(Error::Invalid("file size"));
        }
        let file = Msbt {
            src: src.slice(0, size.into())?,
            big,
            encoding,
            version,
            count,
        };
        // Every section must fit.
        for section in file.sections() {
            section?;
        }
        Ok(file)
    }
}

cartnip_core::probe_by_magic!(Msbt, b"MsgS");

impl<B: Bytes> Msbt<B> {
    fn u32_at(&self, src: &B, at: u64) -> Result<u32> {
        if self.big {
            src.u32_be_at(at)
        } else {
            src.u32_at(at)
        }
    }

    /// Whether the file is big endian, as the Wii U and the 3DS write it.
    #[must_use]
    pub fn is_big_endian(&self) -> bool {
        self.big
    }

    /// The encoding of the text.
    #[must_use]
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// The version, 3 or 4.
    #[must_use]
    pub fn version(&self) -> u8 {
        self.version
    }

    /// The sections, in the order of the file.
    pub fn sections(&self) -> impl Iterator<Item = Result<Section<B>>> + '_ {
        let mut at = HEADER;
        (0..self.count).map(move |_| {
            let head: [u8; 8] = self.src.array_at(at)?;
            let size = if self.big {
                be::u32(&head, 4)
            } else {
                le::u32(&head, 4)
            };
            let body = self.src.slice(at + 16, size.into())?;
            at = (at + 16 + u64::from(size)).next_multiple_of(16);
            Ok(Section {
                kind: [head[0], head[1], head[2], head[3]],
                body,
            })
        })
    }

    /// The body of the first section of this kind, such as `b"ATO1"`.
    pub fn section(&self, kind: &[u8; 4]) -> Result<Option<B>> {
        for section in self.sections() {
            let section = section?;
            if section.kind == *kind {
                return Ok(Some(section.body));
            }
        }
        Ok(None)
    }

    /// The messages (`TXT2`), if there are any.
    pub fn messages(&self) -> Result<Option<Messages<B>>> {
        let Some(body) = self.section(b"TXT2")? else {
            return Ok(None);
        };
        let count = self.u32_at(&body, 0)?;
        let table = body.slice(4, u64::from(count) * 4)?;
        // The offsets must be in order over the whole table, so that the texts do not overlap and
        // reading all of them costs no more than the section.
        let raw = table.bytes_at(0, table.size())?;
        let mut last = 0u32;
        for word in raw.chunks_exact(4) {
            let word = [word[0], word[1], word[2], word[3]];
            let at = if self.big {
                u32::from_be_bytes(word)
            } else {
                u32::from_le_bytes(word)
            };
            if at < last {
                return Err(Error::Invalid("message offsets"));
            }
            last = at;
        }
        Ok(Some(Messages {
            body,
            count,
            big: self.big,
            width: self.encoding.width(),
        }))
    }

    /// The labels (`LBL1`), if there are any.
    pub fn labels(&self) -> Result<Option<Labels<B>>> {
        let Some(body) = self.section(b"LBL1")? else {
            return Ok(None);
        };
        Labels::new(body, self.big).map(Some)
    }

    /// The numbers that stand for labels (`NLI1`), if there are any.
    pub fn number_labels(&self) -> Result<Option<NumberLabels<B>>> {
        let Some(body) = self.section(b"NLI1")? else {
            return Ok(None);
        };
        let count = self.u32_at(&body, 0)?;
        body.slice(4, u64::from(count) * 8)?;
        Ok(Some(NumberLabels {
            body,
            count,
            big: self.big,
        }))
    }

    /// The attributes (`ATR1`), if there are any.
    pub fn attributes(&self) -> Result<Option<Attributes<B>>> {
        let Some(body) = self.section(b"ATR1")? else {
            return Ok(None);
        };
        let count = self.u32_at(&body, 0)?;
        let size = self.u32_at(&body, 4)?;
        body.slice(8, u64::from(count) * u64::from(size))?;
        Ok(Some(Attributes { body, count, size }))
    }

    /// A section of words, such as `TSY1` (the style of each message) or `ATO1` (the offsets of the
    /// attributes, 0xFFFFFFFF for none).
    pub fn words(&self, kind: &[u8; 4]) -> Result<Option<Words<B>>> {
        Ok(self.section(kind)?.map(|body| Words {
            body,
            big: self.big,
        }))
    }

    /// The text of the message with this label, if both exist.
    pub fn message(&self, label: &[u8]) -> Result<Option<B>> {
        let (Some(labels), Some(messages)) = (self.labels()?, self.messages()?) else {
            return Ok(None);
        };
        match labels.find(label)? {
            Some(index) => messages.get(index as usize).map(Some),
            None => Ok(None),
        }
    }

    /// The characters and tags of the raw text of a message, as [`Messages::get`] gives it.
    #[must_use]
    pub fn parts<'a>(&self, raw: &'a [u8]) -> Parts<'a> {
        Parts::new(raw, self.encoding, self.big)
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_msbt`](MsbtExt::as_msbt) to any bytes.
    pub trait MsbtExt {
        /// Interprets these bytes as an MSBT file.
        fn as_msbt -> Msbt;
    }
}

/// One section: its four letters and its body.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Section<B> {
    /// The four letters, such as `b"TXT2"`.
    pub kind: [u8; 4],
    /// The contents, without the 16 bytes before and the padding after.
    pub body: B,
}

/// The messages of a file.
#[derive(Debug, Clone, Copy)]
pub struct Messages<B> {
    body: B,
    count: u32,
    big: bool,
    width: usize,
}

impl<B: Bytes> Messages<B> {
    /// The number of messages.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    fn offset(&self, index: u32) -> Result<u32> {
        let raw = self.body.array_at(4 + u64::from(index) * 4)?;
        Ok(if self.big {
            u32::from_be_bytes(raw)
        } else {
            u32::from_le_bytes(raw)
        })
    }

    /// Where the text in these bytes ends: at its first zero unit that is not part of a tag (whose group
    /// or index may be zero), or at the end, or where a tag is cut off.
    fn end_of_text(&self, raw: &[u8]) -> usize {
        let word = |at: usize| -> usize {
            let pair = [raw[at], raw[at + 1]];
            usize::from(if self.big {
                u16::from_be_bytes(pair)
            } else {
                u16::from_le_bytes(pair)
            })
        };
        let mut at = 0;
        while at + self.width <= raw.len() {
            let unit = &raw[at..at + self.width];
            let value = match self.width {
                1 => u32::from(unit[0]),
                2 => word(at) as u32,
                _ => {
                    let quad = [unit[0], unit[1], unit[2], unit[3]];
                    if self.big {
                        u32::from_be_bytes(quad)
                    } else {
                        u32::from_le_bytes(quad)
                    }
                }
            };
            if value == 0 {
                return at;
            }
            at += self.width;
            match value {
                // A tag: group and index, and for an opening tag a size and the parameters.
                0xE if at + 6 <= raw.len() => at += 6 + word(at + 4),
                0xF if at + 4 <= raw.len() => at += 4,
                0xE | 0xF => return raw.len() / self.width * self.width,
                _ => {}
            }
        }
        at.min(raw.len() / self.width * self.width)
    }

    /// The raw text of a message: the code units of the file's encoding up to the zero that ends it, in
    /// its byte order. [`Msbt::parts`] reads it.
    pub fn get(&self, index: usize) -> Result<B> {
        let index = u32::try_from(index)
            .ok()
            .filter(|&i| i < self.count)
            .ok_or(Error::Invalid("no such message"))?;
        let from = u64::from(self.offset(index)?);
        let to = if index + 1 < self.count {
            u64::from(self.offset(index + 1)?)
        } else {
            self.body.size()
        };
        let len = to
            .checked_sub(from)
            .ok_or(Error::Invalid("message offsets"))?;
        let text = self.body.slice(from, len)?;
        let raw = text.bytes_at(0, len)?;
        let end = self.end_of_text(&raw);
        text.slice(0, end as u64)
    }
}

/// The labels of a file, in a table of slots.
#[derive(Debug, Clone, Copy)]
pub struct Labels<B> {
    body: B,
    slots: u32,
    big: bool,
}

/// A label: its name and the index of its message.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Label<B> {
    /// The name.
    pub name: B,
    /// The index of the message.
    pub index: u32,
}

impl<B: Bytes> Labels<B> {
    /// The labels in a section body: a count of slots, that many pairs of a count and an offset, and the
    /// labels. The project files (MSBP) keep their names of colors, attributes and styles the same way.
    pub fn new(body: B, big_endian: bool) -> Result<Self> {
        let slots = if big_endian {
            body.u32_be_at(0)?
        } else {
            body.u32_at(0)?
        };
        body.slice(4, u64::from(slots) * 8)?;
        Ok(Labels {
            body,
            slots,
            big: big_endian,
        })
    }

    fn word(&self, at: u64) -> Result<u32> {
        let raw = self.body.array_at(at)?;
        Ok(if self.big {
            u32::from_be_bytes(raw)
        } else {
            u32::from_le_bytes(raw)
        })
    }

    /// The number of slots the labels are spread over.
    #[must_use]
    pub fn slot_count(&self) -> u32 {
        self.slots
    }

    /// The slot of a name: the hash of its bytes, modulo the number of slots.
    #[must_use]
    pub fn slot_of(&self, name: &[u8]) -> Option<u32> {
        let hash = name.iter().fold(0u32, |hash, &byte| {
            hash.wrapping_mul(0x492).wrapping_add(u32::from(byte))
        });
        hash.checked_rem(self.slots)
    }

    /// One label, read where the cursor is.
    fn label_at(&self, at: u64) -> Result<(Label<B>, u64)> {
        let len = u64::from(self.body.u8_at(at)?);
        let name = self.body.slice(at + 1, len)?;
        let index = self.word(at + 1 + len)?;
        Ok((Label { name, index }, at + 5 + len))
    }

    /// The index of the message with this name, if there is one.
    pub fn find(&self, name: &[u8]) -> Result<Option<u32>> {
        let Some(slot) = self.slot_of(name) else {
            return Ok(None);
        };
        let at = 4 + u64::from(slot) * 8;
        let (count, mut cursor) = (self.word(at)?, u64::from(self.word(at + 4)?));
        for _ in 0..count {
            let (label, next) = self.label_at(cursor)?;
            if *label.name.read_all()? == *name {
                return Ok(Some(label.index));
            }
            cursor = next;
        }
        Ok(None)
    }

    /// Every label, slot by slot.
    ///
    /// The groups must come in order and not overlap, as they do in every file written by a tool;
    /// otherwise the iterator gives an error and stops.
    pub fn iter(&self) -> impl Iterator<Item = Result<Label<B>>> + '_ {
        let mut state = Walk {
            slot: 0,
            left: 0,
            cursor: 0,
            floor: 4 + u64::from(self.slots) * 8,
            done: false,
        };
        core::iter::from_fn(move || {
            if state.done {
                return None;
            }
            match self.advance(&mut state) {
                Ok(label) => label.map(Ok),
                Err(error) => {
                    state.done = true;
                    Some(Err(error))
                }
            }
        })
    }

    fn advance(&self, state: &mut Walk) -> Result<Option<Label<B>>> {
        while state.left == 0 {
            if state.slot >= self.slots {
                return Ok(None);
            }
            let at = 4 + u64::from(state.slot) * 8;
            let (count, offset) = (self.word(at)?, u64::from(self.word(at + 4)?));
            state.slot += 1;
            if count > 0 {
                if offset < state.floor {
                    return Err(Error::Invalid("label offsets"));
                }
                state.left = count;
                state.cursor = offset;
            }
        }
        let (label, next) = self.label_at(state.cursor)?;
        state.left -= 1;
        state.cursor = next;
        state.floor = next;
        Ok(Some(label))
    }
}

/// Where an iteration over the labels is.
struct Walk {
    slot: u32,
    left: u32,
    cursor: u64,
    floor: u64,
    done: bool,
}

/// The numbers that stand for labels, for a file that has no names.
#[derive(Debug, Clone, Copy)]
pub struct NumberLabels<B> {
    body: B,
    count: u32,
    big: bool,
}

impl<B: Bytes> NumberLabels<B> {
    /// The number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// An entry: the number, and the index of its message.
    pub fn get(&self, index: usize) -> Result<(u32, u32)> {
        let index = u32::try_from(index)
            .ok()
            .filter(|&i| i < self.count)
            .ok_or(Error::Invalid("no such entry"))?;
        let raw: [u8; 8] = self.body.array_at(4 + u64::from(index) * 8)?;
        Ok(if self.big {
            (be::u32(&raw, 0), be::u32(&raw, 4))
        } else {
            (le::u32(&raw, 0), le::u32(&raw, 4))
        })
    }

    /// The index of the message for this number, if there is one.
    pub fn find(&self, number: u32) -> Result<Option<u32>> {
        for index in 0..self.len() {
            let (n, message) = self.get(index)?;
            if n == number {
                return Ok(Some(message));
            }
        }
        Ok(None)
    }
}

/// The attributes: a record of the same size for each message.
#[derive(Debug, Clone, Copy)]
pub struct Attributes<B> {
    body: B,
    count: u32,
    size: u32,
}

impl<B: Bytes> Attributes<B> {
    /// The number of records.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The size of each record.
    #[must_use]
    pub fn record_size(&self) -> u32 {
        self.size
    }

    /// A record, as bytes.
    pub fn get(&self, index: usize) -> Result<B> {
        let index = u32::try_from(index)
            .ok()
            .filter(|&i| i < self.count)
            .ok_or(Error::Invalid("no such attribute"))?;
        self.body.slice(
            8 + u64::from(index) * u64::from(self.size),
            self.size.into(),
        )
    }

    /// What follows the records (the text that some attributes point at), as bytes.
    pub fn rest(&self) -> Result<B> {
        self.body
            .slice_from(8 + u64::from(self.count) * u64::from(self.size))
    }
}

/// A section that is a list of 32-bit words.
#[derive(Debug, Clone, Copy)]
pub struct Words<B> {
    body: B,
    big: bool,
}

impl<B: Bytes> Words<B> {
    /// The number of words.
    #[must_use]
    pub fn len(&self) -> usize {
        (self.body.size() / 4) as usize
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.body.size() < 4
    }

    /// A word.
    pub fn get(&self, index: usize) -> Result<u32> {
        if index >= self.len() {
            return Err(Error::Invalid("no such word"));
        }
        let at = index as u64 * 4;
        if self.big {
            self.body.u32_be_at(at)
        } else {
            self.body.u32_at(at)
        }
    }
}

/// A tag in a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Tag<'a> {
    /// Whether it ends a span (the `0x0F` form) instead of starting one. Those have no parameters.
    pub closing: bool,
    /// The group of the tag.
    pub group: u16,
    /// The index of the tag in its group.
    pub index: u16,
    /// The parameters, as they are in the file.
    pub params: &'a [u8],
}

/// A piece of a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Part<'a> {
    /// A character.
    Char(char),
    /// A tag.
    Tag(Tag<'a>),
}

/// The characters and tags of a text, from [`Msbt::parts`].
#[derive(Debug, Clone)]
pub struct Parts<'a> {
    raw: &'a [u8],
    encoding: Encoding,
    big: bool,
}

impl<'a> Parts<'a> {
    /// The parts of a raw text in this encoding and byte order.
    #[must_use]
    pub fn new(raw: &'a [u8], encoding: Encoding, big_endian: bool) -> Self {
        Parts {
            raw,
            encoding,
            big: big_endian,
        }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        if self.raw.len() < len {
            return Err(Error::Invalid("text is cut off"));
        }
        let (head, rest) = self.raw.split_at(len);
        self.raw = rest;
        Ok(head)
    }

    fn word(&mut self) -> Result<u16> {
        let raw = self.take(2)?;
        Ok(if self.big {
            be::u16(raw, 0)
        } else {
            le::u16(raw, 0)
        })
    }

    /// One code unit, as a number.
    fn unit(&mut self) -> Result<u32> {
        Ok(match self.encoding {
            Encoding::Utf8 => u32::from(self.take(1)?[0]),
            Encoding::Utf16 => u32::from(self.word()?),
            Encoding::Utf32 => {
                let raw = self.take(4)?;
                if self.big {
                    be::u32(raw, 0)
                } else {
                    le::u32(raw, 0)
                }
            }
        })
    }

    fn character(&mut self, first: u32) -> Result<char> {
        let invalid = Error::Invalid("text");
        match self.encoding {
            Encoding::Utf8 => {
                let len = match first {
                    0..=0x7F => 1,
                    0xC2..=0xDF => 2,
                    0xE0..=0xEF => 3,
                    0xF0..=0xF4 => 4,
                    _ => return Err(invalid),
                };
                let mut buf = [first as u8; 4];
                for byte in &mut buf[1..len] {
                    *byte = self.take(1).map_err(|_| Error::Invalid("text"))?[0];
                }
                core::str::from_utf8(&buf[..len])
                    .ok()
                    .and_then(|s| s.chars().next())
                    .ok_or(invalid)
            }
            Encoding::Utf16 => match first {
                0xD800..=0xDBFF => {
                    let low = u32::from(self.word().map_err(|_| Error::Invalid("text"))?);
                    if !(0xDC00..=0xDFFF).contains(&low) {
                        return Err(invalid);
                    }
                    char::from_u32(0x10000 + ((first - 0xD800) << 10) + (low - 0xDC00))
                        .ok_or(invalid)
                }
                _ => char::from_u32(first).ok_or(invalid),
            },
            Encoding::Utf32 => char::from_u32(first).ok_or(invalid),
        }
    }

    fn part(&mut self, first: u32) -> Result<Part<'a>> {
        if first == 0xE || first == 0xF {
            let group = self.word()?;
            let index = self.word()?;
            let closing = first == 0xF;
            let params = if closing {
                &[][..]
            } else {
                let size = usize::from(self.word()?);
                self.take(size)?
            };
            return Ok(Part::Tag(Tag {
                closing,
                group,
                index,
                params,
            }));
        }
        self.character(first).map(Part::Char)
    }
}

impl<'a> Iterator for Parts<'a> {
    type Item = Result<Part<'a>>;

    /// A text that is cut off or has a character that does not exist gives one error, and the end.
    fn next(&mut self) -> Option<Self::Item> {
        if self.raw.is_empty() {
            return None;
        }
        let part = self.unit().and_then(|first| self.part(first));
        if part.is_err() {
            self.raw = &[];
        }
        Some(part)
    }
}
