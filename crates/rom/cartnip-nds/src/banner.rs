use cartnip_core::{Bytes, Error, Format, Result};

/// The icon and titles shown in the console's menu.
#[derive(Debug, Clone, Copy)]
pub struct Banner<B> {
    src: B,
    version: u16,
}

/// Languages a banner can have a title in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Language {
    /// Japanese, title 0.
    Japanese,
    /// English, title 1.
    English,
    /// French, title 2.
    French,
    /// German, title 3.
    German,
    /// Italian, title 4.
    Italian,
    /// Spanish, title 5.
    Spanish,
    /// Chinese, title 6. Banners of version 2 and later have it.
    Chinese,
    /// Korean, title 7. Banners of version 3 and later have it.
    Korean,
}

impl<B: Bytes> Format<B> for Banner<B> {
    fn parse(src: B) -> Result<Self> {
        let version = src.u16_at(0)?;
        let size = match version {
            1 => 0x840,
            2 => 0x940,
            3 | 0x103 => 0xA40,
            _ => return Err(Error::Invalid("unknown banner version")),
        };
        Ok(Banner {
            src: src.slice(0, size)?,
            version,
        })
    }
}

impl<B: Bytes> Banner<B> {
    /// The icon's 32x32 pixels: 16 tiles at 4 bits per pixel, four per row.
    pub fn icon_tiles(&self) -> Result<B> {
        self.src.slice(0x20, 0x200)
    }

    /// The icon's 16 BGR555 colours.
    pub fn icon_palette(&self) -> Result<B> {
        self.src.slice(0x220, 0x20)
    }

    /// The title as zero-terminated UTF-16, or `None` if this banner predates the language.
    pub fn title_bytes(&self, language: Language) -> Result<Option<B>> {
        let (index, since) = match language {
            Language::Chinese => (6, 2),
            Language::Korean => (7, 3),
            other => (other as u64, 1),
        };
        if self.version < since {
            return Ok(None);
        }
        self.src.slice(0x240 + index * 0x100, 0x100).map(Some)
    }

    /// The title, decoded. Damaged characters become U+FFFD.
    pub fn title(&self, language: Language) -> Result<Option<impl Iterator<Item = char>>> {
        let Some(bytes) = self.title_bytes(language)? else {
            return Ok(None);
        };
        let raw: [u8; 0x100] = bytes.array_at(0)?;
        let units = (0..0x80).map(move |i| u16::from_le_bytes([raw[i * 2], raw[i * 2 + 1]]));
        let chars = char::decode_utf16(units.take_while(|&unit| unit != 0));
        Ok(Some(
            chars.map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)),
        ))
    }
}
