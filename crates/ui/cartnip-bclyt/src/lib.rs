//! BCLYT (`CLYT`), a screen layout of the 3DS: the panes that make up a menu or a message window, the
//! names of the textures and fonts they use, the materials that say how, and the groups that animations
//! and the game address them by.
//!
//! The file is a header and sections, each a four-letter name, a size and a body:
//!
//! * `lyt1`, the size of the screen area ([`Bclyt::layout`]);
//! * `txl1` and `fnl1`, the names of the textures (`.bclim`) and fonts (`.bcfnt`) ([`Bclyt::textures`],
//!   [`Bclyt::fonts`]);
//! * `mat1`, the materials ([`Bclyt::materials`]);
//! * panes, in a tree: `pan1` (empty), `pic1` (a picture), `txt1` (a text), `bnd1` (a bounding box) and
//!   `wnd1` (a window), where `pas1` starts the children of the pane before it and `pae1` ends them
//!   ([`Bclyt::panes`]);
//! * groups of panes by name, in a tree the same way with `grs1` and `gre1` ([`Bclyt::groups`]);
//! * `usd1`, user data, which is not read, but is among the [`sections`](Bclyt::sections).
//!
//! Names are bytes (ASCII), as they are in the file. Sizes, positions and coordinates are
//! `f32`.
//!
//! Compared with the CLYT reader of EveryFileExplorer (2015) on the fixtures and on every layout of one game
//! (see the pull request). Not read: the window (`wnd1`) beyond the fields every pane has, the parts of a
//! material after the texture maps, matrices and coordinate generators (texture combiner stages, alpha
//! test, blending, and what follows), and the `prt1` pane of later games (it is skipped, and a `pas1` after it is an error). The meaning of the user data
//! of a pane is not known. Big-endian files are refused, and so are texture and font names of 4096 bytes or
//! more.
#![no_std]

use cartnip_core::{le, trim_zero, Bytes, Confidence, Error, Format, Probe, Result};

/// The size of the header, where the sections start.
const HEADER: u64 = 0x14;

/// The most bytes read to find the end of a texture or font name.
const MAX_NAME: u64 = 0x1000;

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

/// A layout.
#[derive(Debug, Clone, Copy)]
pub struct Bclyt<B> {
    /// The file, as far as its size field says.
    src: B,
    sections: u16,
}

/// One section: its four letters and what follows its 8-byte start.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Section<B> {
    /// The four letters, such as `b"pan1"`.
    pub kind: [u8; 4],
    /// The contents of the section.
    pub body: B,
}

impl<B: Bytes> Format<B> for Bclyt<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"CLYT")?;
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
        for _ in 0..sections {
            at += section_at(&src, at)?.2;
        }
        Ok(Bclyt { src, sections })
    }
}

impl<B: Bytes> Probe<B> for Bclyt<B> {
    fn probe(src: &B) -> Confidence {
        Confidence::from_magic(src, 0, b"CLYT", || Bclyt::parse(src.clone()).is_ok())
    }
}

/// The kind, contents and size of the section at `at`.
fn section_at<B: Bytes>(src: &B, at: u64) -> Result<([u8; 4], B, u64)> {
    let raw: [u8; 8] = src.array_at(at)?;
    let size = u64::from(le::u32(&raw, 4));
    if size < 8 {
        return Err(Error::Invalid("section size"));
    }
    let body = src.slice(at + 8, size - 8)?;
    Ok(([raw[0], raw[1], raw[2], raw[3]], body, size))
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
        let (kind, body, size) = section_at(&self.src, self.at).ok()?;
        self.at += size;
        Some(Section { kind, body })
    }
}

/// How positions in a layout are counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ScreenOrigin {
    /// From the centre, with up as positive.
    Classic,
    /// From the top left.
    Normal,
}

/// The `lyt1` section.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Layout {
    /// Where the positions start from.
    pub origin: ScreenOrigin,
    /// The width of the screen area.
    pub width: f32,
    /// The height of the screen area.
    pub height: f32,
}

/// A list of names: the `txl1` and `fnl1` sections.
#[derive(Debug, Clone, Copy)]
pub struct NameList<B> {
    body: B,
    count: u32,
}

impl<B: Bytes> NameList<B> {
    fn parse(body: B) -> Result<Self> {
        let count = body.u32_at(0)?;
        body.slice(4, u64::from(count) * 4)?;
        Ok(NameList { body, count })
    }

    /// The number of names.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The name at an index, up to its end.
    pub fn get(&self, index: usize) -> Result<B> {
        if index >= self.len() {
            return Err(Error::Invalid("no such name"));
        }
        // The offsets count from the end of the number of names.
        let start = 4 + u64::from(self.body.u32_at(4 + index as u64 * 4)?);
        let rest = self.body.slice_from(start)?;
        // One read of a bounded length: many names can point into the same long text.
        let window = rest.bytes_at(0, rest.size().min(MAX_NAME))?;
        let end = match window.iter().position(|&b| b == 0) {
            Some(end) => end,
            None if rest.size() > MAX_NAME => return Err(Error::Unsupported("name is too long")),
            None => return Err(Error::Invalid("name has no end")),
        };
        rest.slice(0, end as u64)
    }
}

/// How a texture repeats beyond its edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Wrap {
    /// The edge pixels go on.
    Clamp,
    /// The texture repeats.
    Repeat,
    /// The texture repeats, mirrored each time.
    Mirror,
}

impl Wrap {
    fn from_bits(bits: u8) -> Result<Self> {
        match bits & 3 {
            0 => Ok(Wrap::Clamp),
            1 => Ok(Wrap::Repeat),
            2 => Ok(Wrap::Mirror),
            _ => Err(Error::Invalid("texture wrap")),
        }
    }
}

/// How a texture is sampled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Filter {
    /// The nearest pixel.
    Near,
    /// Between pixels.
    Linear,
}

impl Filter {
    fn from_bits(bits: u8) -> Result<Self> {
        match bits >> 2 & 3 {
            0 => Ok(Filter::Near),
            1 => Ok(Filter::Linear),
            _ => Err(Error::Invalid("texture filter")),
        }
    }
}

/// A texture of a material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct TextureMap {
    /// The index in the list of textures.
    pub texture: u16,
    /// Repeat horizontally.
    pub wrap_s: Wrap,
    /// Repeat vertically.
    pub wrap_t: Wrap,
    /// Sampling when the texture is shrunk.
    pub min_filter: Filter,
    /// Sampling when the texture is enlarged.
    pub mag_filter: Filter,
}

/// The move, turn and scale of a texture.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct TextureMatrix {
    /// The move.
    pub translation: [f32; 2],
    /// The turn.
    pub rotation: f32,
    /// The scale.
    pub scale: [f32; 2],
}

/// The materials: the `mat1` section.
#[derive(Debug, Clone, Copy)]
pub struct Materials<B> {
    body: B,
    count: u32,
}

/// What a material says about how it is drawn.
#[derive(Debug, Clone, Copy)]
pub struct Material<B> {
    /// The contents of the material, from its name on, to the end of the section.
    body: B,
    flags: u32,
}

/// Where the texture maps start in a material: after the name, the colours and the flags.
const MAPS: u64 = 0x34;

impl<B: Bytes> Materials<B> {
    fn parse(body: B) -> Result<Self> {
        let count = body.u32_at(0)?;
        body.slice(4, u64::from(count) * 4)?;
        Ok(Materials { body, count })
    }

    /// The number of materials.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The material at an index.
    pub fn get(&self, index: usize) -> Result<Material<B>> {
        if index >= self.len() {
            return Err(Error::Invalid("no such material"));
        }
        // The offsets count from the start of the section, which is 8 bytes before its contents.
        let at = u64::from(self.body.u32_at(4 + index as u64 * 4)?)
            .checked_sub(8)
            .ok_or(Error::Invalid("material offset"))?;
        let body = self.body.slice_from(at)?;
        let flags = body.u32_at(0x30)?;
        let material = Material { body, flags };
        // Everything the flags count must be there.
        material.body.slice(0, material.after_generators())?;
        Ok(material)
    }
}

impl<B: Bytes> Material<B> {
    /// The number of textures.
    #[must_use]
    pub fn texture_map_count(&self) -> u32 {
        self.flags & 3
    }

    /// The number of texture matrices.
    #[must_use]
    pub fn texture_matrix_count(&self) -> u32 {
        self.flags >> 2 & 3
    }

    /// The number of texture coordinate generators.
    #[must_use]
    pub fn tex_coord_gen_count(&self) -> u32 {
        self.flags >> 4 & 3
    }

    /// The number of texture combiner stages, which are not read.
    #[must_use]
    pub fn tev_stage_count(&self) -> u32 {
        self.flags >> 6 & 7
    }

    fn matrices(&self) -> u64 {
        MAPS + u64::from(self.texture_map_count()) * 4
    }

    fn generators(&self) -> u64 {
        self.matrices() + u64::from(self.texture_matrix_count()) * 20
    }

    fn after_generators(&self) -> u64 {
        self.generators() + u64::from(self.tex_coord_gen_count()) * 4
    }

    /// The name.
    pub fn name(&self) -> Result<Name<20>> {
        self.body.array_at(0).map(Name)
    }

    /// The colour the material starts from, as red, green, blue and alpha.
    pub fn buffer_color(&self) -> Result<[u8; 4]> {
        self.body.array_at(0x14)
    }

    /// The six constant colours, as red, green, blue and alpha.
    pub fn constant_colors(&self) -> Result<[[u8; 4]; 6]> {
        let raw: [u8; 24] = self.body.array_at(0x18)?;
        Ok(core::array::from_fn(|i| {
            [raw[i * 4], raw[i * 4 + 1], raw[i * 4 + 2], raw[i * 4 + 3]]
        }))
    }

    /// The flags word, which says how many of each thing the material has.
    #[must_use]
    pub fn flags(&self) -> u32 {
        self.flags
    }

    /// One of the textures.
    pub fn texture_map(&self, index: u32) -> Result<TextureMap> {
        if index >= self.texture_map_count() {
            return Err(Error::Invalid("no such texture map"));
        }
        let raw: [u8; 4] = self.body.array_at(MAPS + u64::from(index) * 4)?;
        Ok(TextureMap {
            texture: le::u16(&raw, 0),
            wrap_s: Wrap::from_bits(raw[2])?,
            min_filter: Filter::from_bits(raw[2])?,
            wrap_t: Wrap::from_bits(raw[3])?,
            mag_filter: Filter::from_bits(raw[3])?,
        })
    }

    /// One of the texture matrices.
    pub fn texture_matrix(&self, index: u32) -> Result<TextureMatrix> {
        if index >= self.texture_matrix_count() {
            return Err(Error::Invalid("no such texture matrix"));
        }
        let raw: [u8; 20] = self
            .body
            .array_at(self.matrices() + u64::from(index) * 20)?;
        let f = |at| f32::from_bits(le::u32(&raw, at));
        Ok(TextureMatrix {
            translation: [f(0), f(4)],
            rotation: f(8),
            scale: [f(12), f(16)],
        })
    }

    /// One of the texture coordinate generators, as its 4 bytes, which are not decoded: the first is
    /// the kind, the second is the source.
    pub fn tex_coord_gen(&self, index: u32) -> Result<[u8; 4]> {
        if index >= self.tex_coord_gen_count() {
            return Err(Error::Invalid("no such coordinate generator"));
        }
        self.body.array_at(self.generators() + u64::from(index) * 4)
    }
}

/// Which kind of pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PaneKind {
    /// `pan1`, with nothing but what every pane has, used to group others.
    Null,
    /// `pic1`, a picture.
    Picture,
    /// `txt1`, a text.
    Text,
    /// `bnd1`, a bounding box.
    Bounding,
    /// `wnd1`, a window.
    Window,
}

/// Where a pane is placed horizontally, relative to its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HorizontalOrigin {
    /// Its left edge.
    Left,
    /// Its middle.
    Center,
    /// Its right edge.
    Right,
}

/// Where a pane is placed vertically, relative to its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum VerticalOrigin {
    /// Its top edge.
    Top,
    /// Its middle.
    Center,
    /// Its bottom edge.
    Bottom,
}

/// The size of the part of a pane that all kinds have, after their 8 bytes at the start.
const PANE: u64 = 0x44;

/// A pane, with the fields every kind has.
#[derive(Debug, Clone, Copy)]
pub struct Pane<B> {
    kind: PaneKind,
    depth: u32,
    body: B,
}

impl<B: Bytes> Pane<B> {
    fn new(kind: PaneKind, depth: u32, body: B) -> Result<Self> {
        body.slice(0, PANE)?;
        let pane = Pane { kind, depth, body };
        if pane.body.u8_at(1)? > 8 {
            return Err(Error::Invalid("pane origin"));
        }
        Ok(pane)
    }

    /// The kind of the pane.
    #[must_use]
    pub fn kind(&self) -> PaneKind {
        self.kind
    }

    /// How many panes it is inside of: 0 for the first.
    #[must_use]
    pub fn depth(&self) -> u32 {
        self.depth
    }

    /// The contents of the section, for what is not read.
    #[must_use]
    pub fn body(&self) -> B {
        self.body.clone()
    }

    fn at(&self, offset: u64) -> Result<u8> {
        self.body.u8_at(offset)
    }

    fn floats<const N: usize>(&self, offset: u64) -> Result<[f32; N]> {
        let mut out = [0.0; N];
        for (i, value) in out.iter_mut().enumerate() {
            *value = f32::from_bits(self.body.u32_at(offset + i as u64 * 4)?);
        }
        Ok(out)
    }

    /// The flags: bit 0 is whether the pane is shown, bit 1 whether the alpha of the panes it is in
    /// counts in it, bit 2 whether its position is adjusted.
    pub fn flags(&self) -> Result<u8> {
        self.at(0)
    }

    /// Where the pane is placed in relation to its position.
    pub fn origin(&self) -> Result<(HorizontalOrigin, VerticalOrigin)> {
        let origin = self.at(1)?;
        Ok((
            match origin % 3 {
                0 => HorizontalOrigin::Left,
                1 => HorizontalOrigin::Center,
                _ => HorizontalOrigin::Right,
            },
            match origin / 3 {
                0 => VerticalOrigin::Top,
                1 => VerticalOrigin::Center,
                _ => VerticalOrigin::Bottom,
            },
        ))
    }

    /// The opacity, 255 for solid.
    pub fn alpha(&self) -> Result<u8> {
        self.at(2)
    }

    /// The fourth byte, whose bits are about how the pane follows the size of the part it is in.
    pub fn extra_flags(&self) -> Result<u8> {
        self.at(3)
    }

    /// The name, by which groups and animations refer to the pane.
    pub fn name(&self) -> Result<Name<16>> {
        self.body.array_at(4).map(Name)
    }

    /// The 8 bytes after the name, which the tools keep for user data.
    pub fn user_data(&self) -> Result<[u8; 8]> {
        self.body.array_at(0x14)
    }

    /// The position.
    pub fn translation(&self) -> Result<[f32; 3]> {
        self.floats(0x1C)
    }

    /// The turn around each axis, in degrees.
    pub fn rotation(&self) -> Result<[f32; 3]> {
        self.floats(0x28)
    }

    /// The scale.
    pub fn scale(&self) -> Result<[f32; 2]> {
        self.floats(0x34)
    }

    /// The width and height.
    pub fn size(&self) -> Result<[f32; 2]> {
        self.floats(0x3C)
    }

    /// What a picture has after the fields of every pane, or `None` for another kind.
    pub fn picture(&self) -> Result<Option<Picture<B>>> {
        if self.kind != PaneKind::Picture {
            return Ok(None);
        }
        let rest = self.body.slice_from(PANE)?;
        // A byte, then a padding byte.
        let count = u64::from(rest.u8_at(0x12)?);
        rest.slice(0x14, count * 32)?;
        Ok(Some(Picture { rest, count }))
    }

    /// What a text has after the fields of every pane, or `None` for another kind.
    pub fn text(&self) -> Result<Option<Text<B>>> {
        if self.kind != PaneKind::Text {
            return Ok(None);
        }
        let rest = self.body.slice_from(PANE)?;
        let raw: [u8; 0x28] = rest.array_at(0)?;
        Ok(Some(Text {
            body: self.body.clone(),
            raw,
        }))
    }
}

/// The part of a picture pane after the fields every pane has.
#[derive(Debug, Clone, Copy)]
pub struct Picture<B> {
    rest: B,
    count: u64,
}

impl<B: Bytes> Picture<B> {
    /// The colours of the corners (top left, top right, bottom left, bottom right), each as red,
    /// green, blue and alpha.
    pub fn vertex_colors(&self) -> Result<[[u8; 4]; 4]> {
        let raw: [u8; 16] = self.rest.array_at(0)?;
        Ok(core::array::from_fn(|i| {
            [raw[i * 4], raw[i * 4 + 1], raw[i * 4 + 2], raw[i * 4 + 3]]
        }))
    }

    /// The index of the material, in the list of materials.
    pub fn material(&self) -> Result<u16> {
        self.rest.u16_at(0x10)
    }

    /// The number of sets of texture coordinates.
    #[must_use]
    pub fn tex_coord_count(&self) -> usize {
        self.count as usize
    }

    /// One set of texture coordinates: the corners, in the order of the colours.
    pub fn tex_coords(&self, index: usize) -> Result<[[f32; 2]; 4]> {
        if index >= self.tex_coord_count() {
            return Err(Error::Invalid("no such texture coordinates"));
        }
        let raw: [u8; 32] = self.rest.array_at(0x14 + index as u64 * 32)?;
        let f = |at| f32::from_bits(le::u32(&raw, at));
        Ok(core::array::from_fn(|i| [f(i * 8), f(i * 8 + 4)]))
    }
}

/// The part of a text pane after the fields every pane has.
#[derive(Debug, Clone, Copy)]
pub struct Text<B> {
    /// The contents of the whole pane section.
    body: B,
    raw: [u8; 0x28],
}

impl<B: Bytes> Text<B> {
    /// The number of characters there is room for.
    #[must_use]
    pub fn capacity(&self) -> u16 {
        le::u16(&self.raw, 0)
    }

    /// The number of characters the text has, as a second count that is stored.
    #[must_use]
    pub fn length(&self) -> u16 {
        le::u16(&self.raw, 2)
    }

    /// The index of the material, in the list of materials.
    #[must_use]
    pub fn material(&self) -> u16 {
        le::u16(&self.raw, 4)
    }

    /// The index of the font, in the list of fonts.
    #[must_use]
    pub fn font(&self) -> u16 {
        le::u16(&self.raw, 6)
    }

    /// Where the text starts in the box (a number that is not decoded).
    #[must_use]
    pub fn position_type(&self) -> u8 {
        self.raw[8]
    }

    /// How lines are aligned (a number that is not decoded).
    #[must_use]
    pub fn alignment(&self) -> u8 {
        self.raw[9]
    }

    /// The flags of the text (not decoded).
    #[must_use]
    pub fn flags(&self) -> u8 {
        self.raw[10]
    }

    /// The colour at the top and the one at the bottom, each as red, green, blue and alpha.
    #[must_use]
    pub fn colors(&self) -> [[u8; 4]; 2] {
        [
            [self.raw[16], self.raw[17], self.raw[18], self.raw[19]],
            [self.raw[20], self.raw[21], self.raw[22], self.raw[23]],
        ]
    }

    /// The width and height of the letters.
    #[must_use]
    pub fn font_size(&self) -> [f32; 2] {
        [
            f32::from_bits(le::u32(&self.raw, 24)),
            f32::from_bits(le::u32(&self.raw, 28)),
        ]
    }

    /// The space between characters.
    #[must_use]
    pub fn char_space(&self) -> f32 {
        f32::from_bits(le::u32(&self.raw, 32))
    }

    /// The space between lines.
    #[must_use]
    pub fn line_space(&self) -> f32 {
        f32::from_bits(le::u32(&self.raw, 36))
    }

    /// The text as the bytes of UTF-16 (little endian), without the zero that ends it.
    pub fn text_bytes(&self) -> Result<B> {
        // The offset counts from the start of the section, which is 8 bytes before its contents.
        let start = u64::from(le::u32(&self.raw, 12))
            .checked_sub(8)
            .ok_or(Error::Invalid("text offset"))?;
        // An empty text can start at the end of the section.
        let rest = self.body.slice_from(start)?;
        if rest.size() == 0 {
            return Ok(rest);
        }
        let all = rest.read_all()?;
        let end = all
            .chunks_exact(2)
            .position(|unit| unit == [0, 0])
            .ok_or(Error::Invalid("text has no end"))?;
        rest.slice(0, end as u64 * 2)
    }
}

/// The panes, in order, with how deep they are.
#[derive(Debug, Clone)]
pub struct Panes<B> {
    sections: Sections<B>,
    depth: u32,
    /// Whether the section before was a pane, which `pas1` needs.
    after_pane: bool,
    failed: bool,
}

impl<B: Bytes> Iterator for Panes<B> {
    type Item = Result<Pane<B>>;

    fn next(&mut self) -> Option<Result<Pane<B>>> {
        if self.failed {
            return None;
        }
        for section in self.sections.by_ref() {
            let kind = match &section.kind {
                b"pan1" => PaneKind::Null,
                b"pic1" => PaneKind::Picture,
                b"txt1" => PaneKind::Text,
                b"bnd1" => PaneKind::Bounding,
                b"wnd1" => PaneKind::Window,
                b"pas1" if self.after_pane => {
                    self.depth += 1;
                    self.after_pane = false;
                    continue;
                }
                b"pas1" => {
                    self.failed = true;
                    return Some(Err(Error::Invalid("children of no known pane")));
                }
                b"pae1" if self.depth > 0 => {
                    self.depth -= 1;
                    self.after_pane = false;
                    continue;
                }
                b"pae1" => {
                    self.failed = true;
                    return Some(Err(Error::Invalid("end of children that did not start")));
                }
                // User data belongs to the pane before it, so `pas1` may still follow.
                b"usd1" => continue,
                // Any other section, such as the `prt1` pane that is not read: what follows it
                // does not belong to the last pane read.
                _ => {
                    self.after_pane = false;
                    continue;
                }
            };
            self.after_pane = true;
            let pane = Pane::new(kind, self.depth, section.body);
            self.failed = pane.is_err();
            return Some(pane);
        }
        None
    }
}

/// A group of panes.
#[derive(Debug, Clone, Copy)]
pub struct Group<B> {
    depth: u32,
    body: B,
    count: u32,
}

impl<B: Bytes> Group<B> {
    fn new(depth: u32, body: B) -> Result<Self> {
        let count = body.u32_at(0x10)?;
        body.slice(0x14, u64::from(count) * 16)?;
        Ok(Group { depth, body, count })
    }

    /// How many groups it is inside of: 0 for the first.
    #[must_use]
    pub fn depth(&self) -> u32 {
        self.depth
    }

    /// The name.
    pub fn name(&self) -> Result<Name<16>> {
        self.body.array_at(0).map(Name)
    }

    /// The number of panes in the group.
    #[must_use]
    pub fn pane_count(&self) -> usize {
        self.count as usize
    }

    /// The name of one of the panes.
    pub fn pane_name(&self, index: usize) -> Result<Name<16>> {
        if index >= self.pane_count() {
            return Err(Error::Invalid("no such pane in the group"));
        }
        self.body.array_at(0x14 + index as u64 * 16).map(Name)
    }
}

/// The groups, in order, with how deep they are.
#[derive(Debug, Clone)]
pub struct Groups<B> {
    sections: Sections<B>,
    depth: u32,
    after_group: bool,
    failed: bool,
}

impl<B: Bytes> Iterator for Groups<B> {
    type Item = Result<Group<B>>;

    fn next(&mut self) -> Option<Result<Group<B>>> {
        if self.failed {
            return None;
        }
        for section in self.sections.by_ref() {
            match &section.kind {
                b"grp1" => {
                    self.after_group = true;
                    let group = Group::new(self.depth, section.body);
                    self.failed = group.is_err();
                    return Some(group);
                }
                b"grs1" if self.after_group => {
                    self.depth += 1;
                    self.after_group = false;
                }
                b"grs1" => {
                    self.failed = true;
                    return Some(Err(Error::Invalid("members of no group")));
                }
                b"gre1" if self.depth > 0 => {
                    self.depth -= 1;
                    self.after_group = false;
                }
                b"gre1" => {
                    self.failed = true;
                    return Some(Err(Error::Invalid("end of members that did not start")));
                }
                _ => {}
            }
        }
        None
    }
}

impl<B: Bytes> Bclyt<B> {
    /// The sections, in order.
    #[must_use]
    pub fn sections(&self) -> Sections<B> {
        Sections {
            src: self.src.clone(),
            at: u64::from(self.src.u16_at(6).unwrap_or(0)),
            left: self.sections,
        }
    }

    fn find(&self, kind: &[u8; 4]) -> Option<B> {
        self.sections().find(|s| &s.kind == kind).map(|s| s.body)
    }

    /// The version number of the format, as stored.
    pub fn version(&self) -> Result<u32> {
        self.src.u32_at(8)
    }

    /// The size of the screen area, from the `lyt1` section.
    pub fn layout(&self) -> Result<Layout> {
        let raw: [u8; 12] = self
            .find(b"lyt1")
            .ok_or(Error::Invalid("no lyt1 section"))?
            .array_at(0)?;
        Ok(Layout {
            origin: match le::u32(&raw, 0) {
                0 => ScreenOrigin::Classic,
                1 => ScreenOrigin::Normal,
                _ => return Err(Error::Invalid("screen origin")),
            },
            width: f32::from_bits(le::u32(&raw, 4)),
            height: f32::from_bits(le::u32(&raw, 8)),
        })
    }

    /// The names of the textures, from the `txl1` section, if there is one.
    pub fn textures(&self) -> Result<Option<NameList<B>>> {
        self.find(b"txl1").map(NameList::parse).transpose()
    }

    /// The names of the fonts, from the `fnl1` section, if there is one.
    pub fn fonts(&self) -> Result<Option<NameList<B>>> {
        self.find(b"fnl1").map(NameList::parse).transpose()
    }

    /// The materials, from the `mat1` section, if there is one.
    pub fn materials(&self) -> Result<Option<Materials<B>>> {
        self.find(b"mat1").map(Materials::parse).transpose()
    }

    /// The panes in the order of the file.
    #[must_use]
    pub fn panes(&self) -> Panes<B> {
        Panes {
            sections: self.sections(),
            depth: 0,
            after_pane: false,
            failed: false,
        }
    }

    /// The groups in the order of the file.
    #[must_use]
    pub fn groups(&self) -> Groups<B> {
        Groups {
            sections: self.sections(),
            depth: 0,
            after_group: false,
            failed: false,
        }
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_bclyt`](BclytExt::as_bclyt) to any bytes.
    pub trait BclytExt {
        /// Interprets these bytes as a BCLYT.
        fn as_bclyt -> Bclyt;
    }
}
