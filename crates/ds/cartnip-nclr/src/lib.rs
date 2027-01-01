//! NCLR, the DS palette file.
//!
//! Usually compressed inside a ROM; decompress it first.
//!
//! The colours were compared with ndspy 4.2.0, but ndspy cannot read NCLR files, so what the
//! header fields mean (depth, size, offset, and the list of palette numbers) was checked against
//! files written by our own fixture script only, not against an independent reader. Damaged and
//! cut files give errors or fewer colours. Not tried on real files. Extended palettes are not
//! told apart, and the palette number list is only used by [`Nclr::palette`].
#![no_std]

use cartnip_bgr555::Palette;
use cartnip_core::{Bytes, Format, Result};
use cartnip_nitro::{payload, NitroFile};
use cartnip_tiles::Depth;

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
        let section = file.require(b"TTLP")?;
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
        Ok(Nclr {
            data: payload(&section, offset.into(), size.into())?,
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
                let mut found = None;
                for i in 0..numbers.size() / 2 {
                    if usize::from(numbers.u16_at(i * 2)?) == number {
                        found = Some(i);
                        break;
                    }
                }
                found
            }
            None => Some(number as u64),
        };
        let size = match self.depth {
            Depth::Bpp4 => 16 * 2,
            Depth::Bpp8 => 256 * 2,
        };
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
