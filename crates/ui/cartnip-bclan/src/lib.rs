//! BCLAN (`CLAN`), a layout animation of the 3DS: how the panes and materials of a [`cartnip-bclyt`]
//! layout move, fade and change texture over time.
//!
//! The file is a header and sections, each a four-letter name, a size and a body. Two are read:
//!
//! * `pat1`, the animation tag: its name, the frame range, and the names of the groups of the layout
//!   that it runs on ([`Bclan::pattern`]);
//! * `pai1`, the animation information: the texture names, and a list of entries, one for each pane or
//!   material that is animated ([`Bclan::animation`]). An entry ([`Entry`]) has tags ([`Tag`], four letters
//!   such as `CLPA` for position, rotation, scale and size, `CLVI` for visibility, `CLTS` for texture
//!   movement, `CLVC` for vertex colours, `CLMC` for material colours and `CLTP` for texture patterns),
//!   a tag has curves ([`Curve`], one for each thing that changes, such as the x position), and a curve has key
//!   frames ([`KeyFrame`]).
//!
//! Other sections (`pah1` in most files of the game tried) are among the [`sections`](Bclan::sections) and are not
//! read. Names are bytes (ASCII), as they are in the file.
//!
//! Compared with the CLAN reader of Switch-Toolbox (KillzXGaming, commit `cadd6f7`) on the fixtures and on
//! every animation of one game (see the pull request). Not read: what lies between the fields of a
//! `pat1` and its name, and the entries for user data (target 2), which are refused. The meaning
//! of the target of a curve, which depends on the tag, is not given by name. Big-endian files are refused.
//!
//! [`cartnip-bclyt`]: https://docs.rs/cartnip-bclyt
#![no_std]

use cartnip_core::{le, trim_zero, Bytes, Confidence, Error, Format, Probe, Result};

/// The size of the header, where the sections start.
const HEADER: u64 = 0x14;

/// A name in a fixed-size field, padded with zeros.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Name<const N: usize>(pub [u8; N]);

impl<const N: usize> Name<N> {
    /// The name without the zeros after it.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        trim_zero(&self.0)
    }
}

/// A layout animation.
#[derive(Debug, Clone, Copy)]
pub struct Bclan<B> {
    /// The file, as far as its size field says.
    src: B,
    sections: u16,
    version: u32,
}

/// One section: its four letters and what follows its 8-byte start.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Section<B> {
    /// The four letters, such as `b"pai1"`.
    pub kind: [u8; 4],
    /// The contents of the section.
    pub body: B,
}

impl<B: Bytes> Format<B> for Bclan<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"CLAN")?;
        match src.array_at(4)? {
            [0xFF, 0xFE] => {}
            [0xFE, 0xFF] => return Err(Error::Unsupported("big-endian")),
            _ => return Err(Error::Invalid("byte order mark")),
        }
        let head: [u8; 0x14] = src.array_at(0)?;
        let src = src.slice(0, le::u32(&head, 0xC).into())?;
        let sections = le::u16(&head, 0x10);
        let mut at = u64::from(le::u16(&head, 6));
        if at < HEADER {
            return Err(Error::Invalid("header size"));
        }
        let (mut tags, mut infos) = (0, 0);
        for _ in 0..sections {
            let (kind, _, size) = section_at(&src, at)?;
            match &kind {
                b"pat1" => tags += 1,
                b"pai1" => infos += 1,
                _ => {}
            }
            at += size;
        }
        if tags > 1 || infos > 1 {
            return Err(Error::Invalid("section given twice"));
        }
        Ok(Bclan {
            src,
            sections,
            version: le::u32(&head, 8),
        })
    }
}

impl<B: Bytes> Probe<B> for Bclan<B> {
    fn probe(src: &B) -> Confidence {
        Confidence::from_magic(src, 0, b"CLAN", || Bclan::parse(src.clone()).is_ok())
    }
}

/// The kind, the whole section (its start included) and the size of the section at `at`.
fn section_at<B: Bytes>(src: &B, at: u64) -> Result<([u8; 4], B, u64)> {
    let raw: [u8; 8] = src.array_at(at)?;
    let size = u64::from(le::u32(&raw, 4));
    if size < 8 {
        return Err(Error::Invalid("section size"));
    }
    let whole = src.slice(at, size)?;
    Ok(([raw[0], raw[1], raw[2], raw[3]], whole, size))
}

/// The bytes at `at` up to the zero that ends them. Reads one byte at a time up to that zero, and
/// copies nothing.
fn text_at<B: Bytes>(src: &B, at: u64) -> Result<B> {
    let mut end = at;
    loop {
        match src.u8_at(end) {
            Ok(0) => break,
            Ok(_) => end += 1,
            Err(_) => return Err(Error::Invalid("name has no end")),
        }
    }
    src.slice(at, end - at)
}

/// `offset + index * size`, which cannot pass 2^64 for 32-bit offsets and 16-bit indexes.
fn nth(offset: u32, index: usize, size: u64) -> u64 {
    u64::from(offset) + index as u64 * size
}

/// The sections, in order.
#[derive(Debug, Clone)]
pub struct Sections<B> {
    src: B,
    at: u64,
    left: u16,
}

impl<B: Bytes> Iterator for Sections<B> {
    type Item = Section<B>;

    fn next(&mut self) -> Option<Section<B>> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        // The sections were checked when the file was parsed.
        let (kind, whole, size) = section_at(&self.src, self.at).ok()?;
        self.at += size;
        let body = whole.slice_from(8).ok()?;
        Some(Section { kind, body })
    }
}

impl<B: Bytes> Bclan<B> {
    /// The version, as the four bytes of the header read as a number (`0x02020000` in the games seen).
    #[must_use]
    pub fn version(&self) -> u32 {
        self.version
    }

    /// The sections in the order of the file.
    #[must_use]
    pub fn sections(&self) -> Sections<B> {
        Sections {
            src: self.src.clone(),
            at: u64::from(u16::from_le_bytes(
                self.src.array_at(6).unwrap_or([0x14, 0]),
            )),
            left: self.sections,
        }
    }

    fn whole_section(&self, kind: &[u8; 4]) -> Result<Option<B>> {
        let mut at = u64::from(self.src.u16_at(6)?);
        for _ in 0..self.sections {
            let (found, whole, size) = section_at(&self.src, at)?;
            if &found == kind {
                return Ok(Some(whole));
            }
            at += size;
        }
        Ok(None)
    }

    /// The animation tag (`pat1`), if there is one.
    pub fn pattern(&self) -> Result<Option<Pattern<B>>> {
        self.whole_section(b"pat1")?.map(Pattern::parse).transpose()
    }

    /// The animation information (`pai1`), if there is one.
    pub fn animation(&self) -> Result<Option<Animation<B>>> {
        self.whole_section(b"pai1")?
            .map(Animation::parse)
            .transpose()
    }
}

/// The `pat1` section: which frames, which groups.
#[derive(Debug, Clone, Copy)]
pub struct Pattern<B> {
    whole: B,
    head: [u8; 0x19],
}

impl<B: Bytes> Pattern<B> {
    fn parse(whole: B) -> Result<Self> {
        let head = whole.array_at(0)?;
        let pattern = Pattern { whole, head };
        // The name starts after the fields.
        if pattern.name_offset() < 0x19 {
            return Err(Error::Invalid("name offset"));
        }
        if pattern.group_count() > 0 {
            pattern.whole.slice(
                nth(pattern.groups_offset(), 0, 0x14),
                u64::from(pattern.group_count()) * 0x14,
            )?;
        }
        Ok(pattern)
    }

    fn name_offset(&self) -> u32 {
        le::u32(&self.head, 0xC)
    }

    fn groups_offset(&self) -> u32 {
        le::u32(&self.head, 0x10)
    }

    /// The order in which this animation is run among others (2 in the games seen).
    #[must_use]
    pub fn order(&self) -> u16 {
        le::u16(&self.head, 8)
    }

    /// The number of groups.
    #[must_use]
    pub fn group_count(&self) -> u16 {
        le::u16(&self.head, 0xA)
    }

    /// The first frame.
    #[must_use]
    pub fn start(&self) -> i16 {
        le::u16(&self.head, 0x14) as i16
    }

    /// The last frame.
    #[must_use]
    pub fn end(&self) -> i16 {
        le::u16(&self.head, 0x16) as i16
    }

    /// Whether the animation is bound to the children of the panes it names as well.
    #[must_use]
    pub fn child_binding(&self) -> bool {
        self.head[0x18] != 0
    }

    /// The name of the animation, up to its end.
    pub fn name(&self) -> Result<B> {
        text_at(&self.whole, u64::from(self.name_offset()))
    }

    /// The name of the group at an index.
    pub fn group(&self, index: usize) -> Result<Name<20>> {
        if index >= usize::from(self.group_count()) {
            return Err(Error::Invalid("no such group"));
        }
        self.whole
            .array_at(nth(self.groups_offset(), index, 0x14))
            .map(Name)
    }
}

/// The `pai1` section: what is animated.
#[derive(Debug, Clone, Copy)]
pub struct Animation<B> {
    whole: B,
    head: [u8; 0x14],
}

impl<B: Bytes> Animation<B> {
    fn parse(whole: B) -> Result<Self> {
        let head: [u8; 0x14] = whole.array_at(0)?;
        let animation = Animation { whole, head };
        if animation.texture_count() > 0 {
            animation
                .whole
                .slice(0x14, u64::from(animation.texture_count()) * 4)?;
        }
        if !animation.is_empty() {
            animation.whole.slice(
                u64::from(le::u32(&animation.head, 0x10)),
                animation.len() as u64 * 4,
            )?;
        }
        Ok(animation)
    }

    /// The length of the animation in frames.
    #[must_use]
    pub fn frames(&self) -> u16 {
        le::u16(&self.head, 8)
    }

    /// Whether it starts again after its last frame.
    #[must_use]
    pub fn looped(&self) -> bool {
        self.head[0xA] != 0
    }

    /// The number of texture names.
    #[must_use]
    pub fn texture_count(&self) -> u16 {
        le::u16(&self.head, 0xC)
    }

    /// The number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        usize::from(le::u16(&self.head, 0xE))
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The name of the texture at an index (the textures that a texture pattern curve picks from), up to
    /// its end.
    pub fn texture(&self, index: usize) -> Result<B> {
        if index >= usize::from(self.texture_count()) {
            return Err(Error::Invalid("no such texture"));
        }
        // The offsets count from the end of the fields, where the table starts.
        let offset = self.whole.u32_at(0x14 + index as u64 * 4)?;
        text_at(&self.whole, 0x14 + u64::from(offset))
    }

    /// The entry at an index.
    pub fn entry(&self, index: usize) -> Result<Entry<B>> {
        if index >= self.len() {
            return Err(Error::Invalid("no such entry"));
        }
        let offset = self
            .whole
            .u32_at(nth(le::u32(&self.head, 0x10), index, 4))?;
        Entry::parse(self.whole.slice_from(u64::from(offset))?)
    }
}

/// What an entry is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Target {
    /// A pane, by its name in the layout.
    Pane,
    /// A material, by its name in the layout.
    Material,
}

/// The animation of one pane or material.
#[derive(Debug, Clone, Copy)]
pub struct Entry<B> {
    /// From the start of the entry to the end of the section.
    data: B,
    head: [u8; 0x18],
    target: Target,
}

impl<B: Bytes> Entry<B> {
    fn parse(data: B) -> Result<Self> {
        let head: [u8; 0x18] = data.array_at(0)?;
        let target = match head[0x15] {
            0 => Target::Pane,
            1 => Target::Material,
            2 => return Err(Error::Unsupported("entry for user data")),
            _ => return Err(Error::Invalid("entry target")),
        };
        let entry = Entry { data, head, target };
        if !entry.is_empty() {
            entry.data.slice(0x18, entry.len() as u64 * 4)?;
        }
        Ok(entry)
    }

    /// The name of the pane or material.
    #[must_use]
    pub fn name(&self) -> Name<20> {
        let mut name = [0; 20];
        name.copy_from_slice(&self.head[..20]);
        Name(name)
    }

    /// What the name is of.
    #[must_use]
    pub fn target(&self) -> Target {
        self.target
    }

    /// The number of tags.
    #[must_use]
    pub fn len(&self) -> usize {
        usize::from(self.head[0x14])
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The tag at an index.
    pub fn tag(&self, index: usize) -> Result<Tag<B>> {
        if index >= self.len() {
            return Err(Error::Invalid("no such tag"));
        }
        let offset = self.data.u32_at(0x18 + index as u64 * 4)?;
        Tag::parse(self.data.slice_from(u64::from(offset))?)
    }
}

/// One kind of change of an entry, such as `CLPA` (position, rotation, scale, size).
#[derive(Debug, Clone, Copy)]
pub struct Tag<B> {
    data: B,
    head: [u8; 8],
}

impl<B: Bytes> Tag<B> {
    fn parse(data: B) -> Result<Self> {
        let head: [u8; 8] = data.array_at(0)?;
        let tag = Tag { data, head };
        if !tag.is_empty() {
            tag.data.slice(8, tag.len() as u64 * 4)?;
        }
        Ok(tag)
    }

    /// The four letters.
    #[must_use]
    pub fn kind(&self) -> [u8; 4] {
        [self.head[0], self.head[1], self.head[2], self.head[3]]
    }

    /// The number of curves.
    #[must_use]
    pub fn len(&self) -> usize {
        usize::from(self.head[4])
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The curve at an index.
    pub fn curve(&self, index: usize) -> Result<Curve<B>> {
        if index >= self.len() {
            return Err(Error::Invalid("no such curve"));
        }
        let offset = self.data.u32_at(8 + index as u64 * 4)?;
        Curve::parse(self.data.slice_from(u64::from(offset))?)
    }
}

/// How the value goes from one key frame to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CurveType {
    /// A value that does not change.
    Constant,
    /// A value that stays until the next key frame.
    Step,
    /// A smooth curve with a slope at each key frame.
    Hermite,
}

/// A key frame.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum KeyFrame {
    /// A key frame of a constant or step curve.
    Step {
        /// The frame.
        frame: f32,
        /// The value: a number, such as the index of a texture or 0 and 1 for visibility.
        value: u16,
    },
    /// A key frame of a hermite curve.
    Hermite {
        /// The frame.
        frame: f32,
        /// The value.
        value: f32,
        /// The slope there.
        slope: f32,
    },
}

impl KeyFrame {
    /// The frame.
    #[must_use]
    pub fn frame(&self) -> f32 {
        match *self {
            KeyFrame::Step { frame, .. } | KeyFrame::Hermite { frame, .. } => frame,
        }
    }
}

/// The change of one value: one curve.
#[derive(Debug, Clone, Copy)]
pub struct Curve<B> {
    data: B,
    head: [u8; 12],
    kind: CurveType,
}

impl<B: Bytes> Curve<B> {
    fn parse(data: B) -> Result<Self> {
        let head: [u8; 12] = data.array_at(0)?;
        let kind = match head[2] {
            0 => CurveType::Constant,
            1 => CurveType::Step,
            2 => CurveType::Hermite,
            _ => return Err(Error::Invalid("curve type")),
        };
        let curve = Curve { data, head, kind };
        if !curve.is_empty() {
            curve.data.slice(
                u64::from(le::u32(&curve.head, 8)),
                curve.len() as u64 * curve.key_size(),
            )?;
        }
        Ok(curve)
    }

    fn key_size(&self) -> u64 {
        match self.kind {
            CurveType::Hermite => 12,
            _ => 8,
        }
    }

    /// Which value of the tag this changes. What the number means depends on the [kind of the
    /// tag](Tag::kind): for `CLPA` 0 to 2 are the position, 3 to 5 the rotation, 6 and 7 the scale and 8 and 9
    /// the size.
    #[must_use]
    pub fn target(&self) -> u8 {
        self.head[1]
    }

    /// The number of the curve among those that change the same target (0 in the games seen).
    #[must_use]
    pub fn index(&self) -> u8 {
        self.head[0]
    }

    /// How the value goes between key frames.
    #[must_use]
    pub fn curve_type(&self) -> CurveType {
        self.kind
    }

    /// The number of key frames.
    #[must_use]
    pub fn len(&self) -> usize {
        usize::from(le::u16(&self.head, 4))
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The key frame at an index.
    pub fn key_frame(&self, index: usize) -> Result<KeyFrame> {
        if index >= self.len() {
            return Err(Error::Invalid("no such key frame"));
        }
        let at = nth(le::u32(&self.head, 8), index, self.key_size());
        Ok(match self.kind {
            CurveType::Hermite => {
                let raw: [u8; 12] = self.data.array_at(at)?;
                KeyFrame::Hermite {
                    frame: f32::from_bits(le::u32(&raw, 0)),
                    value: f32::from_bits(le::u32(&raw, 4)),
                    slope: f32::from_bits(le::u32(&raw, 8)),
                }
            }
            _ => {
                let raw: [u8; 8] = self.data.array_at(at)?;
                KeyFrame::Step {
                    frame: f32::from_bits(le::u32(&raw, 0)),
                    value: le::u16(&raw, 4),
                }
            }
        })
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_bclan`](BclanExt::as_bclan) to any bytes.
    pub trait BclanExt {
        /// Interprets these bytes as a BCLAN.
        fn as_bclan -> Bclan;
    }
}
