//! MSBP (`MsgPrjBn`), the project file of Nintendo's LMS (Layout Message Studio): what the messages of
//! the MSBT files of a game may contain. It shares the container of MSBT, a 0x20-byte header and sections
//! of four letters, a size and a body, each padded to 16 bytes.
//!
//! The sections read here, all optional:
//!
//! * `CLR1` the colors ([`Msbp::colors`]), with their names in `CLB1`;
//! * `ATI2` the attributes ([`Msbp::attributes`]) that `ATR1` of an MSBT holds for each message, with their
//!   names in `ALB1` and the names of their enum values in `ALI2` ([`Msbp::attribute_enum`]);
//! * `TGG2`, `TAG2`, `TGP2` and `TGL2`, the groups of tags, the tags, their parameters and the names of the
//!   values of parameters that are enums ([`Msbp::tag_groups`], [`Msbp::tags`], [`Msbp::parameters`] and
//!   [`Msbp::tag_strings`]);
//! * `SYL3` the styles ([`Msbp::styles`]), with their names in `SLB1`;
//! * `CTI1` the names of the source files ([`Msbp::source_files`]);
//! * `FNT1` the names of fonts ([`Msbp::fonts`]), which only a few Switch games have.
//!
//! The names of colors, attributes and styles are tables of labels like the ones of MSBT
//! ([`Msbp::labels`] gives a [`cartnip_msbt::Labels`]), and every other name is a string in the encoding
//! of the file, read up to its zero.
//!
//! # Limits
//!
//! * Nothing is copied: every getter reads what it needs, so that reading is never more than the bytes it
//!   points at. A string read is at most 1024 units of its encoding, and one that is longer is
//!   refused as unsupported.
//! * Items can share what they point at (a tag that two groups list, a string that many offsets name), and
//!   the crate does not follow them for you: a loop over every tag of every group is as long as the
//!   indices say, whatever the size of the file, so a caller that walks them all should count.
//! * The number of an integer type is kept as it is in the file ([`Kind::Integer`]). [`Kind::int_type`] gives
//!   a size and a sign by the numbering of PylibMS and of the decompiled library, which is the better
//!   supported reading but not a confirmed one: Jungle and the documentation of the format number them
//!   differently (see [`IntType`]).
//! * The indices of tags and parameters are as they are in the file: nothing checks that a tag used by
//!   two groups is meant to be, or that an enum value exists, until you ask for it.
//!
//! # What was checked, and what was not
//!
//! Files written by Jungle 0.0.14 (GPL-3, run as a separate program and not copied) in UTF-8, in both
//! byte orders and versions 3 and 4, and by PylibMS 6.1.8 (MIT) in all three encodings, were read by both
//! of them and by this crate, and what they hold is the same: colors, attributes and their enums, tag
//! groups with their tags, parameters and enum values, styles, source files and fonts. Jungle reads text in UTF-8 only, so the
//! files in UTF-16 and UTF-32 were read by PylibMS alone, and by what the documentation of the format says.
//! Every byte of them was damaged and every length cut, and pairs of extreme words were set together: the
//! result is an error or a value, never a panic.
//!
//! Not checked: any real game file (none was available: no 3DS, Wii U or Switch game was at hand for
//! this), the numbers of the integer types (the two readers disagree; the typed view [`IntType`] follows
//! PylibMS, at about 80% confidence, and no raw real file confirmed it), and the sections that only some games have and that no documentation gives (they are there with
//! [`Msbp::sections`]).
#![no_std]

use cartnip_core::{be, le, Bytes, Error, Format, Result};
pub use cartnip_msbt::{Encoding, Labels};

/// The size of the header, where the sections start.
const HEADER: u64 = 0x20;

/// The most units of a string that are read.
const STRING_UNITS: u64 = 1024;

/// The file: its header and where its sections are.
#[derive(Debug, Clone, Copy)]
pub struct Msbp<B> {
    src: B,
    big: bool,
    encoding: Encoding,
    version: u8,
    count: u16,
}

impl<B: Bytes> Format<B> for Msbp<B> {
    fn parse(src: B) -> Result<Self> {
        let header: [u8; 0x20] = src.array_at(0)?;
        if &header[..8] != b"MsgPrjBn" {
            return Err(Error::BadMagic {
                expected: *b"MsgP",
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
        let file = Msbp {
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

cartnip_core::probe_by_magic!(Msbp, b"MsgP");

cartnip_core::ext_trait! {
    /// Adds [`as_msbp`](MsbpExt::as_msbp) to any bytes.
    pub trait MsbpExt {
        /// Interprets these bytes as an MSBP file.
        fn as_msbp -> Msbp;
    }
}

/// One section: its four letters and its body.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Section<B> {
    /// The four letters, such as `b"TGG2"`.
    pub kind: [u8; 4],
    /// The contents, without the 16 bytes before and the padding after.
    pub body: B,
}

/// The type of a value, of an attribute or of a tag parameter.
///
/// The numbers 0 to 5 are the six integer types, and the sources disagree on which is which; see
/// [`IntType`]. The number is kept as it is in the file, and [`Kind::int_type`] is the typed view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    /// An integer, with its number (0 to 5) in the file.
    Integer(u8),
    /// A 32-bit float (6).
    Float,
    /// A 64-bit float (7).
    Double,
    /// A string (8).
    String,
    /// One of a list of named values (9).
    Enum,
}

/// The size and sign of an integer type, by the numbering of PylibMS 6.1.8: 0 to 2 are unsigned 8, 16 and
/// 32 bits, and 3 to 5 the signed ones.
///
/// **This is the better supported reading, not a confirmed one (about 80% confidence).** What points to it:
/// PylibMS (`lms_datatype.py`); the CLMS library (`ParamType` in `LMS.cs`: unsigned 8, 16 and 32, then the
/// signed duplicates); LibMessageStudio (`LMS_AttrType` in `include/projfile.h`, a decompilation of
/// Nintendo's library, in the same order); a parsed project of Paper Mario on the Switch, where type 2
/// spans 4 bytes with enum attributes packed after it; and a project of Super Mario Odyssey, where type 0
/// holds colour channels (8 bits) and type 1 a 16-bit value. Against it: Jungle 0.0.14 and the
/// documentation of the format at [kinnay/Nintendo-File-Formats](https://github.com/kinnay/Nintendo-File-Formats)
/// (the same author), which number them signed 8, unsigned 8, signed 16, unsigned 16, signed 32, unsigned
/// 32: [`IntType::from_jungle_code`] reads that numbering.
///
/// No raw real file was read here to settle it, and the **signedness of 3 to 5 was not checked against any
/// real data**: the sizes are better supported than the signs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum IntType {
    /// Unsigned 8 bits (0).
    U8,
    /// Unsigned 16 bits (1).
    U16,
    /// Unsigned 32 bits (2).
    U32,
    /// Signed 8 bits (3).
    I8,
    /// Signed 16 bits (4).
    I16,
    /// Signed 32 bits (5).
    I32,
}

impl IntType {
    /// The type of a number of the file, by the numbering of PylibMS, or `None` above 5.
    #[must_use]
    pub fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => IntType::U8,
            1 => IntType::U16,
            2 => IntType::U32,
            3 => IntType::I8,
            4 => IntType::I16,
            5 => IntType::I32,
            _ => return None,
        })
    }

    /// The type that Jungle and the documentation of the format mean by a number (signed 8, unsigned 8,
    /// signed 16, unsigned 16, signed 32, unsigned 32), or `None` above 5. It disagrees with
    /// [`IntType::from_code`] on every number.
    #[must_use]
    pub fn from_jungle_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => IntType::I8,
            1 => IntType::U8,
            2 => IntType::I16,
            3 => IntType::U16,
            4 => IntType::I32,
            5 => IntType::U32,
            _ => return None,
        })
    }

    /// The number of the type in the file, by the numbering of PylibMS.
    #[must_use]
    pub fn code(self) -> u8 {
        match self {
            IntType::U8 => 0,
            IntType::U16 => 1,
            IntType::U32 => 2,
            IntType::I8 => 3,
            IntType::I16 => 4,
            IntType::I32 => 5,
        }
    }

    /// The number of bits: 8, 16 or 32.
    #[must_use]
    pub fn bits(self) -> u32 {
        match self {
            IntType::U8 | IntType::I8 => 8,
            IntType::U16 | IntType::I16 => 16,
            IntType::U32 | IntType::I32 => 32,
        }
    }

    /// Whether the type is signed.
    #[must_use]
    pub fn is_signed(self) -> bool {
        matches!(self, IntType::I8 | IntType::I16 | IntType::I32)
    }
}

impl Kind {
    /// The integer type by the numbering of PylibMS (see [`IntType`], which says how well supported that
    /// is), or `None` if the kind is not an integer.
    #[must_use]
    pub fn int_type(self) -> Option<IntType> {
        match self {
            Kind::Integer(code) => IntType::from_code(code),
            _ => None,
        }
    }

    fn from_code(code: u8) -> Result<Self> {
        Ok(match code {
            0..=5 => Kind::Integer(code),
            6 => Kind::Float,
            7 => Kind::Double,
            8 => Kind::String,
            9 => Kind::Enum,
            _ => return Err(Error::Invalid("value type")),
        })
    }

    /// The number of the type in the file.
    #[must_use]
    pub fn code(self) -> u8 {
        match self {
            Kind::Integer(code) => code,
            Kind::Float => 6,
            Kind::Double => 7,
            Kind::String => 8,
            Kind::Enum => 9,
        }
    }
}

impl<B: Bytes> Msbp<B> {
    /// Whether the file is big endian.
    #[must_use]
    pub fn is_big_endian(&self) -> bool {
        self.big
    }

    /// The encoding of the strings.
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

    /// The body of the first section of this kind, such as `b"CLR1"`.
    pub fn section(&self, kind: &[u8; 4]) -> Result<Option<B>> {
        for section in self.sections() {
            let section = section?;
            if section.kind == *kind {
                return Ok(Some(section.body));
            }
        }
        Ok(None)
    }

    fn order(&self) -> Order {
        Order(self.big)
    }

    /// The table of labels in the section of this kind: `b"CLB1"` for the names of the colors, `b"ALB1"`
    /// for the attributes and `b"SLB1"` for the styles. The index of a label is that of the item.
    pub fn labels(&self, kind: &[u8; 4]) -> Result<Option<Labels<B>>> {
        self.section(kind)?
            .map(|body| Labels::new(body, self.big))
            .transpose()
    }

    /// The colors (`CLR1`), if there are any.
    pub fn colors(&self) -> Result<Option<Colors<B>>> {
        let Some(body) = self.section(b"CLR1")? else {
            return Ok(None);
        };
        let count = self.order().u32(&body, 0)?;
        body.slice(4, u64::from(count) * 4)?;
        Ok(Some(Colors { body, count }))
    }

    /// The attributes (`ATI2`), if there are any.
    pub fn attributes(&self) -> Result<Option<Attributes<B>>> {
        let Some(body) = self.section(b"ATI2")? else {
            return Ok(None);
        };
        let count = self.order().u32(&body, 0)?;
        body.slice(4, u64::from(count) * 8)?;
        Ok(Some(Attributes {
            body,
            count,
            order: self.order(),
        }))
    }

    /// The names of the values of the enum with this number (`ALI2`), as given by
    /// [`Attribute::enum_index`].
    pub fn attribute_enum(&self, index: u16) -> Result<Strings<B>> {
        let order = self.order();
        let body = self
            .section(b"ALI2")?
            .ok_or(Error::Invalid("no such enum"))?;
        if u32::from(index) >= order.u32(&body, 0)? {
            return Err(Error::Invalid("no such enum"));
        }
        let at = u64::from(order.u32(&body, 4 + u64::from(index) * 4)?);
        let count = order.u32(&body, at)?;
        Strings::new(body, count, at + 4, at, order, self.encoding.width() as u64)
    }

    /// The groups of tags (`TGG2`), if there are any.
    pub fn tag_groups(&self) -> Result<Option<TagGroups<B>>> {
        let Some(body) = self.section(b"TGG2")? else {
            return Ok(None);
        };
        let count = self.order().u16(&body, 0)?;
        body.slice(4, u64::from(count) * 4)?;
        Ok(Some(TagGroups {
            body,
            count,
            order: self.order(),
            version: self.version,
            width: self.encoding.width() as u64,
        }))
    }

    /// The tags (`TAG2`), if there are any.
    pub fn tags(&self) -> Result<Option<Tags<B>>> {
        let Some(body) = self.section(b"TAG2")? else {
            return Ok(None);
        };
        let count = self.order().u16(&body, 0)?;
        body.slice(4, u64::from(count) * 4)?;
        Ok(Some(Tags {
            body,
            count,
            order: self.order(),
            width: self.encoding.width() as u64,
        }))
    }

    /// The parameters of tags (`TGP2`), if there are any.
    pub fn parameters(&self) -> Result<Option<Parameters<B>>> {
        let Some(body) = self.section(b"TGP2")? else {
            return Ok(None);
        };
        let count = self.order().u16(&body, 0)?;
        body.slice(4, u64::from(count) * 4)?;
        Ok(Some(Parameters {
            body,
            count,
            order: self.order(),
            width: self.encoding.width() as u64,
        }))
    }

    /// The names of the values of the enums of tag parameters (`TGL2`), if there are any.
    pub fn tag_strings(&self) -> Result<Option<Strings<B>>> {
        let Some(body) = self.section(b"TGL2")? else {
            return Ok(None);
        };
        let count = u32::from(self.order().u16(&body, 0)?);
        Strings::new(
            body,
            count,
            4,
            0,
            self.order(),
            self.encoding.width() as u64,
        )
        .map(Some)
    }

    /// The styles (`SYL3`), if there are any.
    pub fn styles(&self) -> Result<Option<Styles<B>>> {
        let Some(body) = self.section(b"SYL3")? else {
            return Ok(None);
        };
        let count = self.order().u32(&body, 0)?;
        body.slice(4, u64::from(count) * 16)?;
        Ok(Some(Styles {
            body,
            count,
            order: self.order(),
        }))
    }

    /// The names of the source files (`CTI1`), if there are any.
    pub fn source_files(&self) -> Result<Option<Strings<B>>> {
        let Some(body) = self.section(b"CTI1")? else {
            return Ok(None);
        };
        let count = self.order().u32(&body, 0)?;
        Strings::new(
            body,
            count,
            4,
            0,
            self.order(),
            self.encoding.width() as u64,
        )
        .map(Some)
    }

    /// The names of the fonts (`FNT1`), if there are any. Each is a length and the bytes, without a zero.
    pub fn fonts(&self) -> Result<Option<impl Iterator<Item = Result<B>>>> {
        let Some(body) = self.section(b"FNT1")? else {
            return Ok(None);
        };
        let count = self.order().u32(&body, 0)?;
        // Each name takes a byte at least.
        if u64::from(count) > body.size() {
            return Err(Error::Invalid("font count"));
        }
        let mut at = 4;
        let mut left = count;
        Ok(Some(core::iter::from_fn(move || {
            if left == 0 {
                return None;
            }
            left -= 1;
            let name = body
                .u8_at(at)
                .and_then(|len| body.slice(at + 1, len.into()).map(|name| (len, name)));
            match name {
                Ok((len, name)) => {
                    at += 1 + u64::from(len);
                    Some(Ok(name))
                }
                Err(error) => {
                    left = 0;
                    Some(Err(error))
                }
            }
        })))
    }
}

/// The byte order of a file, for reading numbers.
#[derive(Debug, Clone, Copy)]
struct Order(bool);

impl Order {
    fn u16<B: Bytes>(self, src: &B, at: u64) -> Result<u16> {
        if self.0 {
            src.u16_be_at(at)
        } else {
            src.u16_at(at)
        }
    }

    fn u32<B: Bytes>(self, src: &B, at: u64) -> Result<u32> {
        if self.0 {
            src.u32_be_at(at)
        } else {
            src.u32_at(at)
        }
    }
}

/// The string that starts here, up to its zero unit (of `width` bytes).
fn string_at<B: Bytes>(body: &B, at: u64, width: u64) -> Result<B> {
    let room = body
        .size()
        .checked_sub(at)
        .ok_or(Error::Invalid("string is out of its section"))?;
    let window = room.min(STRING_UNITS * width + width);
    let bytes = body.bytes_at(at, window)?;
    let units = bytes.chunks_exact(width as usize);
    let end = units
        .enumerate()
        .find(|(_, unit)| unit.iter().all(|&byte| byte == 0))
        .map(|(n, _)| n as u64 * width);
    match end {
        Some(end) => body.slice(at, end),
        None if room > window => Err(Error::Unsupported("string is too long")),
        None => Err(Error::Invalid("string has no end")),
    }
}

/// A list of `u16` indices.
#[derive(Debug, Clone, Copy)]
pub struct Indices<B> {
    body: B,
    order: Order,
}

impl<B: Bytes> Indices<B> {
    fn new(body: &B, at: u64, count: u16, order: Order) -> Result<Self> {
        Ok(Indices {
            body: body.slice(at, u64::from(count) * 2)?,
            order,
        })
    }

    /// The number of indices.
    #[must_use]
    pub fn len(&self) -> usize {
        (self.body.size() / 2) as usize
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.body.size() < 2
    }

    /// An index.
    pub fn get(&self, index: usize) -> Result<u16> {
        if index >= self.len() {
            return Err(Error::Invalid("no such index"));
        }
        self.order.u16(&self.body, index as u64 * 2)
    }
}

/// Strings in a list of offsets: the values of an enum, the names of the enum values of tag parameters, or the
/// names of the source files.
#[derive(Debug, Clone, Copy)]
pub struct Strings<B> {
    body: B,
    count: u32,
    table: u64,
    base: u64,
    order: Order,
    width: u64,
}

impl<B: Bytes> Strings<B> {
    fn new(body: B, count: u32, table: u64, base: u64, order: Order, width: u64) -> Result<Self> {
        body.slice(table, u64::from(count) * 4)?;
        Ok(Strings {
            body,
            count,
            table,
            base,
            order,
            width,
        })
    }

    /// The number of strings.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// A string, as bytes in the encoding of the file, without its zero.
    pub fn get(&self, index: usize) -> Result<B> {
        if index >= self.len() {
            return Err(Error::Invalid("no such string"));
        }
        let offset = self.order.u32(&self.body, self.table + index as u64 * 4)?;
        string_at(&self.body, self.base + u64::from(offset), self.width)
    }
}

/// The colors of a file.
#[derive(Debug, Clone, Copy)]
pub struct Colors<B> {
    body: B,
    count: u32,
}

impl<B: Bytes> Colors<B> {
    /// The number of colors.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// A color, as red, green, blue and alpha.
    pub fn get(&self, index: usize) -> Result<[u8; 4]> {
        if index >= self.len() {
            return Err(Error::Invalid("no such color"));
        }
        self.body.array_at(4 + index as u64 * 4)
    }
}

/// The attributes of a file.
#[derive(Debug, Clone, Copy)]
pub struct Attributes<B> {
    body: B,
    count: u32,
    order: Order,
}

/// An attribute: the type and place of one value in the `ATR1` record of each message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Attribute {
    /// The type of the value.
    pub kind: Kind,
    /// For an enum, the number of its list of names, for [`Msbp::attribute_enum`]; otherwise
    /// whatever the file has.
    pub enum_index: u16,
    /// The offset of the value in a record.
    pub offset: u32,
}

impl<B: Bytes> Attributes<B> {
    /// The number of attributes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// An attribute.
    pub fn get(&self, index: usize) -> Result<Attribute> {
        if index >= self.len() {
            return Err(Error::Invalid("no such attribute"));
        }
        let at = 4 + index as u64 * 8;
        Ok(Attribute {
            kind: Kind::from_code(self.body.u8_at(at)?)?,
            enum_index: self.order.u16(&self.body, at + 2)?,
            offset: self.order.u32(&self.body, at + 4)?,
        })
    }
}

/// The groups of tags of a file.
#[derive(Debug, Clone, Copy)]
pub struct TagGroups<B> {
    body: B,
    count: u16,
    order: Order,
    version: u8,
    width: u64,
}

/// A group of tags.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct TagGroup<B> {
    /// The number of the group that the text of a message names: stored in version 4, and the index of
    /// the group in version 3.
    pub id: u16,
    /// The indices of its tags, in [`Msbp::tags`].
    pub tags: Indices<B>,
    /// Its name.
    pub name: B,
}

impl<B: Bytes> TagGroups<B> {
    /// The number of groups.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count.into()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// A group.
    pub fn get(&self, index: usize) -> Result<TagGroup<B>> {
        if index >= self.len() {
            return Err(Error::Invalid("no such group"));
        }
        let at = u64::from(self.order.u32(&self.body, 4 + index as u64 * 4)?);
        let (id, at) = if self.version == 4 {
            (self.order.u16(&self.body, at)?, at + 2)
        } else {
            (index as u16, at)
        };
        let count = self.order.u16(&self.body, at)?;
        let tags = Indices::new(&self.body, at + 2, count, self.order)?;
        let name = string_at(&self.body, at + 2 + u64::from(count) * 2, self.width)?;
        Ok(TagGroup { id, tags, name })
    }
}

/// The tags of a file.
#[derive(Debug, Clone, Copy)]
pub struct Tags<B> {
    body: B,
    count: u16,
    order: Order,
    width: u64,
}

/// A tag.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Tag<B> {
    /// The indices of its parameters, in [`Msbp::parameters`].
    pub parameters: Indices<B>,
    /// Its name.
    pub name: B,
}

impl<B: Bytes> Tags<B> {
    /// The number of tags.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count.into()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// A tag.
    pub fn get(&self, index: usize) -> Result<Tag<B>> {
        if index >= self.len() {
            return Err(Error::Invalid("no such tag"));
        }
        let at = u64::from(self.order.u32(&self.body, 4 + index as u64 * 4)?);
        let count = self.order.u16(&self.body, at)?;
        let parameters = Indices::new(&self.body, at + 2, count, self.order)?;
        let name = string_at(&self.body, at + 2 + u64::from(count) * 2, self.width)?;
        Ok(Tag { parameters, name })
    }
}

/// The parameters of tags of a file.
#[derive(Debug, Clone, Copy)]
pub struct Parameters<B> {
    body: B,
    count: u16,
    order: Order,
    width: u64,
}

/// A parameter of a tag.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Parameter<B> {
    /// Its type.
    pub kind: Kind,
    /// For an enum, the indices of the names of its values, in [`Msbp::tag_strings`]; empty otherwise.
    pub values: Indices<B>,
    /// Its name.
    pub name: B,
}

impl<B: Bytes> Parameters<B> {
    /// The number of parameters.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count.into()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// A parameter.
    pub fn get(&self, index: usize) -> Result<Parameter<B>> {
        if index >= self.len() {
            return Err(Error::Invalid("no such parameter"));
        }
        let at = u64::from(self.order.u32(&self.body, 4 + index as u64 * 4)?);
        let kind = Kind::from_code(self.body.u8_at(at)?)?;
        let (values, name_at) = if kind == Kind::Enum {
            let count = self.order.u16(&self.body, at + 2)?;
            (
                Indices::new(&self.body, at + 4, count, self.order)?,
                at + 4 + u64::from(count) * 2,
            )
        } else {
            (Indices::new(&self.body, at + 1, 0, self.order)?, at + 1)
        };
        let name = string_at(&self.body, name_at, self.width)?;
        Ok(Parameter { kind, values, name })
    }
}

/// The styles of a file.
#[derive(Debug, Clone, Copy)]
pub struct Styles<B> {
    body: B,
    count: u32,
    order: Order,
}

/// A style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Style {
    /// The width of the region the text is in.
    pub region_width: u32,
    /// The number of lines.
    pub line_number: u32,
    /// The index of its font, if it has one.
    pub font_index: Option<u32>,
    /// The index of its base color, in [`Msbp::colors`], if it has one.
    pub color_index: Option<u32>,
}

impl<B: Bytes> Styles<B> {
    /// The number of styles.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// A style. A font or a color of `0xFFFFFFFF` is none.
    pub fn get(&self, index: usize) -> Result<Style> {
        if index >= self.len() {
            return Err(Error::Invalid("no such style"));
        }
        let at = 4 + index as u64 * 16;
        let some = |n: u32| (n != u32::MAX).then_some(n);
        Ok(Style {
            region_width: self.order.u32(&self.body, at)?,
            line_number: self.order.u32(&self.body, at + 4)?,
            font_index: some(self.order.u32(&self.body, at + 8)?),
            color_index: some(self.order.u32(&self.body, at + 12)?),
        })
    }
}
