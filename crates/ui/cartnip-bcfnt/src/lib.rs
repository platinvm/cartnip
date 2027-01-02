//! BCFNT (`CFNT`), the bitmap font of the 3DS: glyphs drawn on texture sheets, a map from character
//! codes to glyphs, and the width of each glyph.
//!
//! The file is a header and blocks: `FINF` (the font: height, ascent, default width, and where the
//! other blocks are), `TGLP` (the sheets), `CWDH` (widths, one block for each range of glyphs) and
//! `CMAP` (maps from codes to glyphs, one block for each range of codes). A pointer in the file is
//! the offset of the *contents* of a block, after its 8-byte header, and the blocks of one kind form a
//! chain through them.
//!
//! The sheets are given as the bytes of the file, in the format of the GPU named by
//! [`SheetFormat`]; turning them into pixels is for a texture crate (most fonts use 4-bit alpha).
//! [`Bcfnt::glyph_cell`] says where a glyph is on its sheet.
//!
//! Compared with `bcfnt2charset` from dnasdw's 3dsfont (character codes to glyph indices, through
//! every kind of map) and the layout of NintendoWare's `ResourceFormat.h` as written there; the
//! glyph lookup, widths and cell positions were also compared with libctru's font code (see the
//! pull request). Tried on the 7 different fonts of one game (Pokemon X). Not read: glyph-type fonts
//! (`CGLP`, outlines), the `CFNA` signature, and the encoding is only reported, not applied. Sheets
//! with the compressed flag are refused when asked for. Big-endian files are refused.
#![no_std]

use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};

/// How the codes of a font are to be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Encoding {
    /// UTF-8. The references (3dsfont, libctru) have no such code, so this is from the
    /// NintendoWare font format alone and was not tried on any file.
    Utf8,
    /// UTF-16 code units.
    Unicode,
    /// Shift JIS.
    ShiftJis,
    /// Windows-1252.
    Cp1252,
}

/// How the pixels of a texture sheet are stored, with the numbers of the GPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SheetFormat {
    /// 8 bits of each of red, green, blue and alpha.
    Rgba8,
    /// 8 bits of each of red, green and blue.
    Rgb8,
    /// 5 bits of red, green and blue, 1 of alpha.
    Rgb5a1,
    /// 5, 6 and 5 bits of red, green and blue.
    Rgb565,
    /// 4 bits of each of red, green, blue and alpha.
    Rgba4,
    /// 8 bits of luminance and 8 of alpha.
    La8,
    /// Two 8-bit values, for normal maps.
    Hilo8,
    /// 8 bits of luminance.
    L8,
    /// 8 bits of alpha.
    A8,
    /// 4 bits of luminance and 4 of alpha.
    La4,
    /// 4 bits of luminance.
    L4,
    /// 4 bits of alpha.
    A4,
    /// ETC1 blocks.
    Etc1,
    /// ETC1 blocks, each with 64 bits of 4-bit alpha before it.
    Etc1A4,
}

impl SheetFormat {
    /// Bits of each pixel.
    #[must_use]
    pub fn bits_per_pixel(self) -> u32 {
        match self {
            SheetFormat::Rgba8 => 32,
            SheetFormat::Rgb8 => 24,
            SheetFormat::Rgb5a1
            | SheetFormat::Rgb565
            | SheetFormat::Rgba4
            | SheetFormat::La8
            | SheetFormat::Hilo8 => 16,
            SheetFormat::L8 | SheetFormat::A8 | SheetFormat::La4 | SheetFormat::Etc1A4 => 8,
            SheetFormat::L4 | SheetFormat::A4 | SheetFormat::Etc1 => 4,
        }
    }

    fn from_code(code: u16) -> Result<Self> {
        Ok(match code {
            0 => SheetFormat::Rgba8,
            1 => SheetFormat::Rgb8,
            2 => SheetFormat::Rgb5a1,
            3 => SheetFormat::Rgb565,
            4 => SheetFormat::Rgba4,
            5 => SheetFormat::La8,
            6 => SheetFormat::Hilo8,
            7 => SheetFormat::L8,
            8 => SheetFormat::A8,
            9 => SheetFormat::La4,
            10 => SheetFormat::L4,
            11 => SheetFormat::A4,
            12 => SheetFormat::Etc1,
            13 => SheetFormat::Etc1A4,
            _ => return Err(Error::Invalid("sheet format")),
        })
    }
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
    pub advance: i8,
}

impl CharWidth {
    fn from_bytes(raw: [u8; 3]) -> Self {
        CharWidth {
            left: raw[0] as i8,
            glyph: raw[1],
            advance: raw[2] as i8,
        }
    }
}

/// Where a glyph is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct GlyphCell {
    /// The sheet it is on.
    pub sheet: u32,
    /// Its left edge in pixels, from the left of the sheet.
    pub x: u32,
    /// Its top edge in pixels, from the top of the sheet.
    pub y: u32,
}

/// A font.
#[derive(Debug, Clone, Copy)]
pub struct Bcfnt<B> {
    src: B,
    /// Where the contents of the first `CWDH` and `CMAP` blocks are, or 0.
    widths: u32,
    maps: u32,
    /// The number of blocks in the file: no chain is longer.
    blocks: u32,
    encoding: Encoding,
    line_feed: i8,
    alter: u16,
    default_width: CharWidth,
    height: u8,
    width: u8,
    ascent: u8,
    cell: [u8; 2],
    baseline: i8,
    max_char_width: u8,
    sheet_size: u32,
    sheet_count: u16,
    format: SheetFormat,
    compressed: bool,
    columns: u16,
    rows: u16,
    sheet_dims: [u16; 2],
    sheet_data: u32,
}

/// The contents of the block whose contents are at `at`, after checking that it is `magic`.
fn block_at<B: Bytes>(src: &B, at: u32, magic: &[u8; 4]) -> Result<B> {
    let start = u64::from(at)
        .checked_sub(8)
        .ok_or(Error::Invalid("block pointer"))?;
    src.expect_magic(start, magic)?;
    let size = u64::from(src.u32_at(start + 4)?);
    src.slice(
        at.into(),
        size.checked_sub(8).ok_or(Error::Invalid("block size"))?,
    )
}

impl<B: Bytes> Format<B> for Bcfnt<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"CFNT")?;
        match src.array_at(4)? {
            [0xFF, 0xFE] => {}
            [0xFE, 0xFF] => return Err(Error::Unsupported("big-endian")),
            _ => return Err(Error::Invalid("byte order mark")),
        }
        let head: [u8; 0x10] = src.array_at(4)?;
        // The file ends where it says, whatever follows it.
        let src = src.slice(0, le::u32(&head, 8).into())?;
        let (mut at, blocks) = (u64::from(le::u16(&head, 2)), le::u32(&head, 12));
        // The first FINF, and TGLP, which the pointers of the first must agree with.
        let mut finf = None;
        for _ in 0..blocks {
            let raw: [u8; 8] = src.array_at(at)?;
            let size = u64::from(le::u32(&raw, 4));
            if size < 8 {
                return Err(Error::Invalid("block size"));
            }
            src.slice(at, size)?;
            if &raw[..4] == b"FINF" && finf.is_none() {
                finf = Some(src.slice(at + 8, size - 8)?);
            }
            at += size;
        }
        let finf = finf.ok_or(Error::Invalid("no FINF block"))?;
        let raw: [u8; 0x17] = finf.array_at(0)?;
        match raw[0] {
            1 => {}
            0 => return Err(Error::Unsupported("glyph fonts")),
            _ => return Err(Error::Invalid("font type")),
        }
        let encoding = match raw[7] {
            0 => Encoding::Utf8,
            1 => Encoding::Unicode,
            2 => Encoding::ShiftJis,
            3 => Encoding::Cp1252,
            _ => return Err(Error::Invalid("encoding")),
        };
        let tglp = block_at(&src, le::u32(&raw, 8), b"TGLP")?;
        let t: [u8; 0x18] = tglp.array_at(0)?;
        let format_code = le::u16(&t, 0xA);
        let format = SheetFormat::from_code(format_code & 0x7FFF)?;
        let (columns, rows) = (le::u16(&t, 0xC), le::u16(&t, 0xE));
        let sheet_dims = [le::u16(&t, 0x10), le::u16(&t, 0x12)];
        if t[0] == 0 || t[1] == 0 || columns == 0 || rows == 0 || sheet_dims.contains(&0) {
            return Err(Error::Invalid("empty cell or sheet"));
        }
        // The cells, each with a line of border on its right and below, must fit the sheet.
        let grid = |count: u16, cell: u8| u32::from(count) * (u32::from(cell) + 1);
        if grid(columns, t[0]) > u32::from(sheet_dims[0])
            || grid(rows, t[1]) > u32::from(sheet_dims[1])
        {
            return Err(Error::Invalid("cells do not fit the sheet"));
        }
        let sheet_size = le::u32(&t, 4);
        let pixels = u64::from(sheet_dims[0]) * u64::from(sheet_dims[1]);
        if u64::from(sheet_size) < pixels * u64::from(format.bits_per_pixel()) / 8 {
            return Err(Error::Invalid("sheet size"));
        }
        let (widths, maps) = (le::u32(&raw, 0xC), le::u32(&raw, 0x10));
        // The first block of each chain must be the right one, the rest are checked on the way.
        if widths != 0 {
            block_at(&src, widths, b"CWDH")?;
        }
        if maps != 0 {
            block_at(&src, maps, b"CMAP")?;
        }
        Ok(Bcfnt {
            widths,
            maps,
            blocks,
            encoding,
            line_feed: raw[1] as i8,
            alter: le::u16(&raw, 2),
            default_width: CharWidth::from_bytes([raw[4], raw[5], raw[6]]),
            height: raw[0x14],
            width: raw[0x15],
            ascent: raw[0x16],
            cell: [t[0], t[1]],
            baseline: t[2] as i8,
            max_char_width: t[3],
            sheet_size,
            sheet_count: le::u16(&t, 8),
            format,
            compressed: format_code & 0x8000 != 0,
            columns,
            rows,
            sheet_dims,
            sheet_data: le::u32(&t, 0x14),
            src,
        })
    }
}

impl<B: Bytes> Probe<B> for Bcfnt<B> {
    fn probe(src: &B) -> Confidence {
        Confidence::from_magic(src, 0, b"CFNT", || Bcfnt::parse(src.clone()).is_ok())
    }
}

impl<B: Bytes> Bcfnt<B> {
    /// How the codes of the font are to be read.
    #[must_use]
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// The distance from one line to the next.
    #[must_use]
    pub fn line_feed(&self) -> i8 {
        self.line_feed
    }

    /// The height of the font.
    #[must_use]
    pub fn height(&self) -> u8 {
        self.height
    }

    /// The width of the font.
    #[must_use]
    pub fn width(&self) -> u8 {
        self.width
    }

    /// The height of the font above the baseline.
    #[must_use]
    pub fn ascent(&self) -> u8 {
        self.ascent
    }

    /// The glyph to draw for a character that is not in the font, if there is one.
    #[must_use]
    pub fn alternate_glyph(&self) -> Option<u16> {
        (self.alter != u16::MAX).then_some(self.alter)
    }

    /// The measures of a glyph that has none of its own.
    #[must_use]
    pub fn default_width(&self) -> CharWidth {
        self.default_width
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

    /// The number of texture sheets.
    #[must_use]
    pub fn sheet_count(&self) -> u16 {
        self.sheet_count
    }

    /// How the pixels of the sheets are stored.
    #[must_use]
    pub fn sheet_format(&self) -> SheetFormat {
        self.format
    }

    /// Whether the sheets are compressed, in which case [`sheet`](Bcfnt::sheet) refuses them.
    #[must_use]
    pub fn is_compressed(&self) -> bool {
        self.compressed
    }

    /// The width and height of every sheet, in pixels.
    #[must_use]
    pub fn sheet_size(&self) -> (u16, u16) {
        (self.sheet_dims[0], self.sheet_dims[1])
    }

    /// How many glyphs are in each row and column of a sheet.
    #[must_use]
    pub fn sheet_grid(&self) -> (u16, u16) {
        (self.columns, self.rows)
    }

    /// The number of glyphs the sheets have room for.
    #[must_use]
    pub fn glyph_capacity(&self) -> u64 {
        u64::from(self.sheet_count) * u64::from(self.columns) * u64::from(self.rows)
    }

    /// The bytes of one texture sheet.
    pub fn sheet(&self, index: u16) -> Result<B> {
        if index >= self.sheet_count {
            return Err(Error::Invalid("no such sheet"));
        }
        if self.compressed {
            return Err(Error::Unsupported("compressed sheets"));
        }
        let at = u64::from(self.sheet_data) + u64::from(index) * u64::from(self.sheet_size);
        self.src.slice(at, self.sheet_size.into())
    }

    /// Where a glyph is on its sheet: cells are one pixel apart, with one pixel before the first.
    pub fn glyph_cell(&self, glyph: u16) -> Result<GlyphCell> {
        let per_sheet = u32::from(self.columns) * u32::from(self.rows);
        if u64::from(glyph) >= self.glyph_capacity() {
            return Err(Error::Invalid("no such glyph"));
        }
        let (sheet, in_sheet) = (u32::from(glyph) / per_sheet, u32::from(glyph) % per_sheet);
        let (line, column) = (
            in_sheet / u32::from(self.columns),
            in_sheet % u32::from(self.columns),
        );
        Ok(GlyphCell {
            sheet,
            x: column * (u32::from(self.cell[0]) + 1) + 1,
            y: line * (u32::from(self.cell[1]) + 1) + 1,
        })
    }

    /// The contents of the block after the one whose contents are at `at`, if any.
    fn next(&self, at: u32, magic: &[u8; 4], steps: &mut u32) -> Result<Option<B>> {
        if at == 0 {
            return Ok(None);
        }
        // A chain of more blocks than the file has has a loop.
        *steps += 1;
        if *steps > self.blocks {
            return Err(Error::Invalid("chain of blocks is too long"));
        }
        block_at(&self.src, at, magic).map(Some)
    }

    /// The glyph of a character code, or `None` if no map has it.
    pub fn glyph_index(&self, code: u32) -> Result<Option<u16>> {
        let Ok(code) = u16::try_from(code) else {
            return Ok(None);
        };
        let (mut at, mut steps) = (self.maps, 0);
        while let Some(map) = self.next(at, b"CMAP", &mut steps)? {
            let raw: [u8; 12] = map.array_at(0)?;
            let (first, last) = (le::u16(&raw, 0), le::u16(&raw, 2));
            at = le::u32(&raw, 8);
            if first > last {
                return Err(Error::Invalid("code range"));
            }
            if !(first..=last).contains(&code) {
                continue;
            }
            let rest = u64::from(code - first);
            match le::u16(&raw, 4) {
                0 => {
                    let glyph = u32::from(map.u16_at(12)?) + u32::from(code - first);
                    // 0xFFFF is "no glyph" here as in the other methods (libctru does the same).
                    return match u16::try_from(glyph) {
                        Ok(glyph) => Ok((glyph != u16::MAX).then_some(glyph)),
                        Err(_) => Err(Error::Invalid("glyph index")),
                    };
                }
                1 => {
                    // The table has an entry for every code of the range.
                    let count = u64::from(last - first) + 1;
                    map.slice(12, count * 2)?;
                    let glyph = map.u16_at(12 + rest * 2)?;
                    return Ok((glyph != u16::MAX).then_some(glyph));
                }
                2 => {
                    let count = u64::from(map.u16_at(12)?);
                    map.slice(14, count * 4)?;
                    for i in 0..count {
                        let pair: [u8; 4] = map.array_at(14 + i * 4)?;
                        if le::u16(&pair, 0) == code {
                            let glyph = le::u16(&pair, 2);
                            return Ok((glyph != u16::MAX).then_some(glyph));
                        }
                    }
                }
                _ => return Err(Error::Invalid("map method")),
            }
        }
        Ok(None)
    }

    /// The measures of a glyph: those of the first width block that has it, otherwise the default.
    pub fn char_width(&self, glyph: u16) -> Result<CharWidth> {
        let (mut at, mut steps) = (self.widths, 0);
        while let Some(table) = self.next(at, b"CWDH", &mut steps)? {
            let raw: [u8; 8] = table.array_at(0)?;
            let (first, last) = (le::u16(&raw, 0), le::u16(&raw, 2));
            at = le::u32(&raw, 4);
            if first > last {
                return Err(Error::Invalid("glyph range"));
            }
            if (first..=last).contains(&glyph) {
                let count = u64::from(last - first) + 1;
                table.slice(8, count * 3)?;
                let entry: [u8; 3] = table.array_at(8 + u64::from(glyph - first) * 3)?;
                return Ok(CharWidth::from_bytes(entry));
            }
        }
        Ok(self.default_width)
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_bcfnt`](BcfntExt::as_bcfnt) to any bytes.
    pub trait BcfntExt {
        /// Interprets these bytes as a BCFNT.
        fn as_bcfnt -> Bcfnt;
    }
}
