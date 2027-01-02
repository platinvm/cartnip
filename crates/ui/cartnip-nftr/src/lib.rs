//! NFTR (`RTFN`), the bitmap font of the DS: glyphs of 1 or 2 bits a pixel, a map from character
//! codes to glyphs, and the width of each glyph.
//!
//! The file is a 16-byte header and blocks: `FINF` (the font: line feed, default width, encoding and
//! where the other blocks are), `CGLP` (the glyph cells), `CWDH` (widths, one block for each range of
//! glyphs) and `CMAP` (maps from codes to glyphs, one block for each range of codes). Block
//! names are stored reversed (`FNIF`), and blocks start on a multiple of 4 bytes while their sizes do not
//! have to be. A pointer in the file is the offset of the *contents* of a block, after its 8-byte header.
//! The first block of each kind is found through `FINF`, the others through the `next` field of the
//! one before. A `next` that does not lead to a block of the right kind ends the chain: every
//! `CWDH` of the fonts of Pokemon Black points at offset 0x10.
//!
//! Some games, Pokemon Black among them, store the three width bytes of a glyph at the start of its
//! cell, which makes the cell 3 bytes bigger than its pixels, and leave the `CWDH` blocks meaningless
//! (an empty range, or a range with bytes of zero). [`Nftr::has_cell_widths`] says when the cell is
//! bigger than the pixels by those 3 bytes, and [`Nftr::char_width`] then reads them there.
//! This rule is the one of NintyFont, not something the file states.
//!
//! Compared with two independent readers: Nds4j (`NitroFont`, Java: fields, maps, widths and the
//! pixels of every glyph, on fonts written by our script) and NintyFont (`NFTR` classes, C++: the same
//! fields, the width of every glyph, and the cell widths of real fonts). Tried on the 5 fonts of
//! Pokemon Black, which are the only ones in the ROMs of Black, HeartGold and Platinum that could be
//! found (see the pull request). Not read: the `TGLP` type of font (refused as unsupported), glyphs
//! rotated or laid out vertically (the flags byte is given, and [`Nftr::pixel`] refuses them), and
//! the encoding is only reported, not applied. Not compared with anything: fonts of version 0x0102
//! (with height, width and ascent in `FINF`) other than on our own files, as no real file has them.
//! The size in the header is ignored. Damaged or cut files are errors, and nothing is allocated for them.
#![no_std]

use cartnip_core::{le, Bytes, Error, Format, Result};

/// How the codes of a font are to be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Encoding {
    /// UTF-8.
    Utf8,
    /// UTF-16 code units.
    Unicode,
    /// Shift JIS.
    ShiftJis,
    /// Windows-1252.
    Cp1252,
}

/// The horizontal measures of a glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct CharWidth {
    /// Space before the glyph.
    pub left: i8,
    /// Width of the glyph's pixels.
    pub glyph: u8,
    /// How far to move on after it.
    pub advance: u8,
}

impl CharWidth {
    fn from_bytes(raw: [u8; 3]) -> Self {
        CharWidth {
            left: raw[0] as i8,
            glyph: raw[1],
            advance: raw[2],
        }
    }
}

/// A font.
#[derive(Debug, Clone, Copy)]
pub struct Nftr<B> {
    src: B,
    version: u16,
    /// Where the contents of the first `CWDH` and `CMAP` blocks are, or 0.
    widths: u32,
    maps: u32,
    /// The number of blocks in the file: no chain is longer.
    blocks: u16,
    encoding: Encoding,
    line_feed: u8,
    default_glyph: u16,
    default_width: CharWidth,
    /// Height, width and ascent, when `FINF` has them.
    metrics: Option<[u8; 3]>,
    cell: [u8; 2],
    cell_size: u16,
    baseline: i8,
    max_char_width: u8,
    depth: u8,
    flags: u8,
    /// The contents of the `CGLP` block, after its 8 bytes of measures.
    glyphs: B,
    glyph_count: u32,
    cell_widths: bool,
}

/// What a block at `at` (a pointer to its contents) says, if it is the one named `magic`: `None`
/// for a pointer that leads nowhere or to another block, an error for a block that does not fit.
fn find_block<B: Bytes>(src: &B, at: u32, magic: &[u8; 4]) -> Result<Option<B>> {
    let Some(start) = u64::from(at).checked_sub(8) else {
        return Ok(None);
    };
    let Ok(head) = src.array_at::<8>(start) else {
        return Ok(None);
    };
    if &head[..4] != magic {
        return Ok(None);
    }
    let size = u64::from(le::u32(&head, 4));
    let len = size.checked_sub(8).ok_or(Error::Invalid("block size"))?;
    src.slice(at.into(), len).map(Some)
}

/// Like [`find_block`], for a pointer that must lead to the block.
fn block_at<B: Bytes>(src: &B, at: u32, magic: &[u8; 4]) -> Result<B> {
    find_block(src, at, magic)?.ok_or(Error::Invalid("block pointer"))
}

impl<B: Bytes> Format<B> for Nftr<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"RTFN")?;
        let head: [u8; 16] = src.array_at(0)?;
        match [head[4], head[5]] {
            [0xFF, 0xFE] => {}
            _ => return Err(Error::Invalid("byte order mark")),
        }
        if le::u16(&head, 12) != 16 {
            return Err(Error::Invalid("header size"));
        }
        // The file size in the header is not used: in the real fonts of Pokemon Black it is smaller
        // than the file, and the blocks go past it.
        let blocks = le::u16(&head, 14);
        // Every block fits, and the first is `FINF`.
        let (mut at, mut finf) = (16u64, None);
        for i in 0..blocks {
            let raw: [u8; 8] = src.array_at(at)?;
            let size = u64::from(le::u32(&raw, 4));
            if size < 8 {
                return Err(Error::Invalid("block size"));
            }
            let contents = src.slice(at + 8, size - 8)?;
            if i == 0 {
                if &raw[..4] != b"FNIF" {
                    return Err(Error::Invalid("first block"));
                }
                finf = Some(contents);
            }
            // Blocks start at multiples of 4, their sizes need not be.
            at = (at + size + 3) & !3;
        }
        let finf = finf.ok_or(Error::Invalid("no FINF block"))?;
        // Without height, width and ascent the block is 0x1C bytes, with them 0x20.
        let metrics = match finf.size() {
            20 => None,
            24 => {
                let m: [u8; 3] = finf.array_at(20)?;
                Some(m)
            }
            _ => return Err(Error::Invalid("FINF size")),
        };
        let raw: [u8; 20] = finf.array_at(0)?;
        match raw[0] {
            0 => {}
            1 => return Err(Error::Unsupported("texture fonts")),
            _ => return Err(Error::Invalid("font type")),
        }
        let encoding = match raw[7] {
            0 => Encoding::Utf8,
            1 => Encoding::Unicode,
            2 => Encoding::ShiftJis,
            3 => Encoding::Cp1252,
            _ => return Err(Error::Invalid("encoding")),
        };
        let cglp = block_at(&src, le::u32(&raw, 8), b"PLGC")?;
        let c: [u8; 8] = cglp.array_at(0)?;
        let (cell, cell_size, depth) = ([c[0], c[1]], le::u16(&c, 2), c[6]);
        if !matches!(depth, 1 | 2) {
            return Err(Error::Invalid("depth"));
        }
        if cell[0] == 0 || cell[1] == 0 {
            return Err(Error::Invalid("empty cell"));
        }
        let packed = packed_size(cell, depth);
        if u32::from(cell_size) < packed {
            return Err(Error::Invalid("cell size"));
        }
        let glyphs = cglp.slice_from(8)?;
        let (widths, maps) = (le::u32(&raw, 12), le::u32(&raw, 16));
        // The first block of each chain must be the right one, the rest are checked on the way.
        if widths != 0 {
            block_at(&src, widths, b"HDWC")?;
        }
        if maps != 0 {
            block_at(&src, maps, b"PAMC")?;
        }
        Ok(Nftr {
            version: le::u16(&head, 6),
            widths,
            maps,
            blocks,
            encoding,
            line_feed: raw[1],
            default_glyph: le::u16(&raw, 2),
            default_width: CharWidth::from_bytes([raw[4], raw[5], raw[6]]),
            metrics,
            cell,
            cell_size,
            baseline: c[4] as i8,
            max_char_width: c[5],
            depth,
            flags: c[7],
            glyph_count: (glyphs.size() / u64::from(cell_size)) as u32,
            glyphs,
            cell_widths: u32::from(cell_size) == packed + 3,
            src,
        })
    }
}

/// The bytes the pixels of a cell take.
fn packed_size(cell: [u8; 2], depth: u8) -> u32 {
    (u32::from(cell[0]) * u32::from(cell[1]) * u32::from(depth)).div_ceil(8)
}

cartnip_core::probe_by_magic!(Nftr, b"RTFN");

impl<B: Bytes> Nftr<B> {
    /// The version of the format, such as 0x0101.
    #[must_use]
    pub fn version(&self) -> u16 {
        self.version
    }

    /// How the codes of the font are to be read.
    #[must_use]
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// The distance from one line to the next.
    #[must_use]
    pub fn line_feed(&self) -> u8 {
        self.line_feed
    }

    /// The glyph to draw for a character that is not in the font.
    #[must_use]
    pub fn default_glyph(&self) -> u16 {
        self.default_glyph
    }

    /// The measures of a glyph that has none of its own.
    #[must_use]
    pub fn default_width(&self) -> CharWidth {
        self.default_width
    }

    /// The height of the font, if the file says (from version 0x0102 on).
    #[must_use]
    pub fn height(&self) -> Option<u8> {
        self.metrics.map(|m| m[0])
    }

    /// The width of the font, if the file says.
    #[must_use]
    pub fn width(&self) -> Option<u8> {
        self.metrics.map(|m| m[1])
    }

    /// The height of the font above the baseline, if the file says.
    #[must_use]
    pub fn ascent(&self) -> Option<u8> {
        self.metrics.map(|m| m[2])
    }

    /// The width and height of the cell of one glyph, in pixels.
    #[must_use]
    pub fn cell_size(&self) -> (u8, u8) {
        (self.cell[0], self.cell[1])
    }

    /// The distance from the top of a cell to the baseline.
    #[must_use]
    pub fn baseline(&self) -> i8 {
        self.baseline
    }

    /// The widest glyph.
    #[must_use]
    pub fn max_char_width(&self) -> u8 {
        self.max_char_width
    }

    /// Bits of each pixel, 1 or 2.
    #[must_use]
    pub fn depth(&self) -> u8 {
        self.depth
    }

    /// The flags of the glyph block: 0 for pixels laid out in rows, anything else (rotated or vertical
    /// glyphs) is not read by [`pixel`](Nftr::pixel).
    #[must_use]
    pub fn flags(&self) -> u8 {
        self.flags
    }

    /// The number of glyphs the glyph block has room for.
    #[must_use]
    pub fn glyph_count(&self) -> u32 {
        self.glyph_count
    }

    /// Whether each cell starts with the three width bytes of its glyph (see the crate documentation).
    #[must_use]
    pub fn has_cell_widths(&self) -> bool {
        self.cell_widths
    }

    /// The bytes of one cell in the file.
    #[must_use]
    pub fn cell_bytes(&self) -> u16 {
        self.cell_size
    }

    /// The whole cell of a glyph, as stored.
    fn cell(&self, glyph: u16) -> Result<B> {
        if u32::from(glyph) >= self.glyph_count {
            return Err(Error::Invalid("no such glyph"));
        }
        let size = u64::from(self.cell_size);
        self.glyphs.slice(u64::from(glyph) * size, size)
    }

    /// The bytes of the pixels of a glyph: the bits of each pixel follow each other from the top
    /// left, a row after the other, with no padding between rows, the first bit in the top of the
    /// byte.
    pub fn glyph_bitmap(&self, glyph: u16) -> Result<B> {
        let skip = if self.cell_widths { 3 } else { 0 };
        self.cell(glyph)?
            .slice(skip, packed_size(self.cell, self.depth).into())
    }

    /// One pixel of a glyph, from 0 to the largest number `depth` bits hold: 0 is empty.
    pub fn pixel(&self, glyph: u16, x: u8, y: u8) -> Result<u8> {
        if x >= self.cell[0] || y >= self.cell[1] {
            return Err(Error::Invalid("no such pixel"));
        }
        if self.flags != 0 {
            return Err(Error::Unsupported("rotated or vertical glyphs"));
        }
        let bitmap = self.glyph_bitmap(glyph)?;
        let bit = (u64::from(y) * u64::from(self.cell[0]) + u64::from(x)) * u64::from(self.depth);
        let byte = bitmap.u8_at(bit / 8)?;
        let shift = 8 - u64::from(self.depth) - bit % 8;
        Ok((byte >> shift) & ((1 << self.depth) - 1))
    }

    /// The contents of the block after the one whose contents are at `at`, if any.
    fn next(&self, at: u32, magic: &[u8; 4], steps: &mut u32) -> Result<Option<B>> {
        if at == 0 {
            return Ok(None);
        }
        // A chain of more blocks than the file has has a loop.
        *steps += 1;
        if *steps > u32::from(self.blocks) {
            return Err(Error::Invalid("chain of blocks is too long"));
        }
        find_block(&self.src, at, magic)
    }

    /// The glyph of a character code, or `None` if no map has it.
    pub fn glyph_index(&self, code: u32) -> Result<Option<u16>> {
        let Ok(code) = u16::try_from(code) else {
            return Ok(None);
        };
        let (mut at, mut steps) = (self.maps, 0);
        while let Some(map) = self.next(at, b"PAMC", &mut steps)? {
            let raw: [u8; 12] = map.array_at(0)?;
            let (first, last) = (le::u16(&raw, 0), le::u16(&raw, 2));
            at = le::u32(&raw, 8);
            let glyph = match le::u16(&raw, 4) {
                0 | 1 if first > last => return Err(Error::Invalid("code range")),
                0 | 1 if !(first..=last).contains(&code) => continue,
                0 => {
                    let glyph = u32::from(map.u16_at(12)?) + u32::from(code - first);
                    u16::try_from(glyph).map_err(|_| Error::Invalid("glyph index"))?
                }
                1 => {
                    // The table has an entry for every code of the range.
                    let count = u64::from(last - first) + 1;
                    map.slice(12, count * 2)?;
                    map.u16_at(12 + u64::from(code - first) * 2)?
                }
                2 => {
                    // Pairs of a code and a glyph, whatever the range says.
                    let count = u64::from(map.u16_at(12)?);
                    map.slice(14, count * 4)?;
                    let mut found = u16::MAX;
                    for i in 0..count {
                        let pair: [u8; 4] = map.array_at(14 + i * 4)?;
                        if le::u16(&pair, 0) == code {
                            found = le::u16(&pair, 2);
                            break;
                        }
                    }
                    found
                }
                _ => return Err(Error::Invalid("map method")),
            };
            // 0xFFFF is "no glyph": the next map may have one.
            if glyph != u16::MAX {
                if u32::from(glyph) >= self.glyph_count {
                    return Err(Error::Invalid("glyph index"));
                }
                return Ok(Some(glyph));
            }
        }
        Ok(None)
    }

    /// The measures of a glyph that has its own: in its cell if [`has_cell_widths`](Nftr::has_cell_widths),
    /// otherwise in the first width block that has it, or `None`.
    ///
    /// A width block whose first glyph is after its last has no glyphs, as in the real fonts of
    /// Pokemon Black (and for NintyFont and Nds4j).
    pub fn own_width(&self, glyph: u16) -> Result<Option<CharWidth>> {
        if self.cell_widths {
            let raw: [u8; 3] = self.cell(glyph)?.array_at(0)?;
            return Ok(Some(CharWidth::from_bytes(raw)));
        }
        if u32::from(glyph) >= self.glyph_count {
            return Err(Error::Invalid("no such glyph"));
        }
        let (mut at, mut steps) = (self.widths, 0);
        while let Some(table) = self.next(at, b"HDWC", &mut steps)? {
            let raw: [u8; 8] = table.array_at(0)?;
            let (first, last) = (le::u16(&raw, 0), le::u16(&raw, 2));
            at = le::u32(&raw, 4);
            if first <= last && (first..=last).contains(&glyph) {
                let count = u64::from(last - first) + 1;
                table.slice(8, count * 3)?;
                let entry: [u8; 3] = table.array_at(8 + u64::from(glyph - first) * 3)?;
                return Ok(Some(CharWidth::from_bytes(entry)));
            }
        }
        Ok(None)
    }

    /// The measures of a glyph: its own (see [`own_width`](Nftr::own_width)), otherwise the default.
    pub fn char_width(&self, glyph: u16) -> Result<CharWidth> {
        Ok(self.own_width(glyph)?.unwrap_or(self.default_width))
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_nftr`](NftrExt::as_nftr) to any bytes.
    pub trait NftrExt {
        /// Interprets these bytes as an NFTR.
        fn as_nftr -> Nftr;
    }
}
