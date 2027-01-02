//! NCLR, the DS palette file.
//!
//! Usually compressed inside a ROM; decompress it first.
//!
//! The colours were compared with ndspy 4.2.0, but ndspy cannot read NCLR files, so what the
//! header fields mean (depth, size, offset, and the list of palette numbers) was checked against
//! files written by our own fixture script only, not against an independent reader. Damaged and
//! cut files give errors or fewer colours. Extended palettes are not told apart, and the palette
//! number list is only used by [`Nclr::palette`].
//!
//! # The size field of a file with a palette number list
//!
//! In 4 NCLR files of the DS Pokemon games tried (read only: Platinum and HeartGold, none are kept
//! here), the size of the palette data in the TTLP section is smaller than the data that follows,
//! and the `PMCP` list agrees with the data, not with the size: the field is 16 palettes' worth of
//! colours minus what is stored (64 bytes for 14 palettes, 160 for 11). Another 570 such files
//! have a field that is too big for the section. NitroPaint, a palette editor that knows this
//! about the DS tools (it calls it the G2D bug), ignores the field when the list is there and
//! reads as many palettes as the list has. So does this crate: with a `PMCP` list, the data is
//! that many palettes from the offset on, or what is left of the section if that is less. Without
//! the list, the size field is used, cut to the section. The files were not compared with a
//! second reader, only with that reading of NitroPaint's code, and ndspy has none.
#![no_std]

use cartnip_bgr555::Palette;
use cartnip_core::{le, Bytes, Error, Format, Result};
use cartnip_nitro::NitroFile;
use cartnip_tiles::Depth;

/// Bytes in one palette: 16 colours for 4bpp tiles, 256 for 8bpp.
fn palette_bytes(depth: Depth) -> u64 {
    match depth {
        Depth::Bpp4 => 16 * 2,
        Depth::Bpp8 => 256 * 2,
    }
}

/// Palettes (`.NCLR`).
#[derive(Debug, Clone, Copy)]
pub struct Nclr<B> {
    data: B,
    depth: Depth,
    numbers: Option<B>,
}

impl<B: Bytes> Format<B> for Nclr<B> {
    fn parse(src: B) -> Result<Self> {
        let file = NitroFile::open(src, b"RLCN")?;
        let part = file.require_section(b"TTLP")?;
        let section = &part.data;
        let depth = Depth::from_nitro(section.u16_at(0)?.into())?;
        let (size, offset) = (section.u32_at(8)?, section.u32_at(12)?);
        // Files that leave out unused palettes list the numbers of the ones they have.
        let numbers = match file.find(b"PMCP")? {
            Some(list) => {
                let count = u64::from(list.u16_at(0)?);
                Some(list.slice(list.u32_at(4)?.into(), count * 2)?)
            }
            None => None,
        };
        let data = match &numbers {
            // The size field of such a file is not the size of what is stored: the DS tools
            // write 16 palettes' worth (or 256 colours) minus what is stored there, so it is
            // too small, and too big if the palettes are few. The list says how many there are.
            Some(numbers) => {
                let stored = (numbers.size() / 2).saturating_mul(palette_bytes(depth));
                let rest = part.payload(offset.into(), 0)?;
                if part.truncated && stored > rest.size() {
                    return Err(Error::OutOfBounds {
                        offset: offset.into(),
                        len: stored,
                        size: section.size(),
                    });
                }
                rest.slice(0, stored.min(rest.size()))?
            }
            None => part.payload(offset.into(), size.into())?,
        };
        Ok(Nclr {
            data,
            depth,
            numbers,
        })
    }
}

impl<B: Bytes> Nclr<B> {
    /// The depth of the tiles these colours are for.
    pub fn depth(&self) -> Depth {
        self.depth
    }

    /// All colours as one list, in stored order.
    ///
    /// That is also their order in video memory, unless the file leaves out unused palettes.
    /// [`palette`](Self::palette) takes care of that.
    pub fn colors(&self) -> Palette<B> {
        Palette::new(self.data.clone())
    }

    /// A palette by its number: 16 colours for 4bpp tiles, 256 for 8bpp. `None` if the file
    /// does not have it.
    pub fn palette(&self, number: usize) -> Result<Option<Palette<B>>> {
        let index = match &self.numbers {
            Some(numbers) => {
                let list = numbers.read_all()?;
                list.chunks_exact(2)
                    .position(|pair| usize::from(le::u16(pair, 0)) == number)
                    .map(|index| index as u64)
            }
            None => Some(number as u64),
        };
        let size = palette_bytes(self.depth);
        let start = index.map_or(u64::MAX, |index| index.saturating_mul(size));
        match self.data.size().checked_sub(start) {
            None | Some(0) => Ok(None),
            Some(left) => self
                .data
                .slice(start, size.min(left))
                .map(|data| Some(Palette::new(data))),
        }
    }
}

impl<B: Bytes> cartnip_core::Probe<B> for Nclr<B> {
    fn probe(src: &B) -> cartnip_core::Confidence {
        use cartnip_core::Confidence;
        match Nclr::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(cartnip_core::Error::BadMagic { .. } | cartnip_core::Error::OutOfBounds { .. }) => {
                Confidence::No
            }
            Err(_) => Confidence::Maybe,
        }
    }
}

/// Adds [`as_nclr`](NclrExt::as_nclr) to any bytes.
pub trait NclrExt: Bytes {
    /// Interprets these bytes as palettes.
    #[allow(clippy::wrong_self_convention)]
    fn as_nclr(self) -> Result<Nclr<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> NclrExt for B {}
