//! NCER, the DS cell file: sprites built from hardware objects.
//!
//! Usually compressed inside a ROM; decompress it first.
//!
//! Cells, bounds and objects were compared with Nds4j 1.0.0 (`CellBank`), on fixtures written by
//! our own script and on every NCER in three DS ROMs (see the pull request for the counts). Not
//! compared with anything independent: [`Ncer::tile_step`] (Nds4j scales it with the colour depth
//! as well, and it is unclear which is right), and the bounds flag, of which only the values 0 and 1
//! occur in the real files. The name (`LABL`), extension (`UEXT`), transfer and attribute tables
//! are not read. Damaged and cut files give errors, and nothing is allocated for them.
#![no_std]

use cartnip_core::{le, Bytes, Format, Result};
use cartnip_nitro::NitroFile;

/// Sprites built from hardware objects (`.NCER`).
#[derive(Debug, Clone, Copy)]
pub struct Ncer<B> {
    cells: B,
    count: u16,
    cell_size: u8,
    mapping: u32,
}

impl<B: Bytes> Format<B> for Ncer<B> {
    fn parse(src: B) -> Result<Self> {
        let section = NitroFile::open(src, b"RECN")?.require_whole(b"KBEC")?;
        let head: [u8; 12] = section.array_at(0)?;
        let count = le::u16(&head, 0);
        // Cells may carry a bounding box.
        let cell_size = if le::u16(&head, 2) & 1 != 0 { 16 } else { 8 };
        let cells = section.slice_from(le::u32(&head, 4).into())?;
        cells.slice(0, u64::from(count) * u64::from(cell_size))?;
        Ok(Ncer {
            cells,
            count,
            cell_size,
            mapping: le::u32(&head, 8),
        })
    }
}

/// One sprite.
#[derive(Debug, Clone, Copy)]
pub struct Cell<B> {
    objects: B,
    /// Left, top, right and bottom edges, if stored.
    pub bounds: Option<[i16; 4]>,
}

impl<B: Bytes> Ncer<B> {
    /// Number of cells.
    pub fn len(&self) -> usize {
        self.count.into()
    }

    /// Whether there are no cells.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// How many bytes apart consecutive tile numbers are, or `None` if the tiles are a sheet,
    /// 1024 bytes to a row.
    pub fn tile_step(&self) -> Option<u32> {
        (self.mapping < 4).then(|| 32 << self.mapping)
    }

    /// One cell.
    pub fn get(&self, index: usize) -> Result<Cell<B>> {
        let size = u64::from(self.cell_size);
        let table = self.cells.slice(0, u64::from(self.count) * size)?;
        let at = (index as u64).saturating_mul(size);
        let head: [u8; 8] = table.array_at(at)?;
        let bounds = if size == 16 {
            let b: [u8; 8] = table.array_at(at + 8)?;
            let edge = |i: usize| le::u16(&b, i * 2) as i16;
            // Stored as right, bottom, left, top.
            Some([edge(2), edge(3), edge(0), edge(1)])
        } else {
            None
        };
        let start = table.size() + u64::from(le::u32(&head, 4));
        let objects = self.cells.slice(start, u64::from(le::u16(&head, 0)) * 6)?;
        Ok(Cell { objects, bounds })
    }
}

impl<B: Bytes> Cell<B> {
    /// The objects that make up this cell. The first is drawn on top.
    pub fn objects(&self) -> impl Iterator<Item = Result<Object>> + '_ {
        (0..self.objects.size() / 6).map(|i| {
            let raw: [u8; 6] = self.objects.array_at(i * 6)?;
            Ok(Object([
                le::u16(&raw, 0),
                le::u16(&raw, 2),
                le::u16(&raw, 4),
            ]))
        })
    }
}

/// The three hardware attributes of one object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Object(pub [u16; 3]);

impl Object {
    /// Horizontal position relative to the cell.
    pub const fn x(self) -> i16 {
        ((self.0[1] << 7) as i16) >> 7
    }
    /// Vertical position relative to the cell.
    pub const fn y(self) -> i8 {
        self.0[0] as i8
    }
    /// Width and height in pixels, or `None` for the forbidden shape.
    pub const fn size(self) -> Option<(u8, u8)> {
        Some(match (self.0[0] >> 14, self.0[1] >> 14) {
            (0, n) => (8 << n, 8 << n),
            (1, 0) => (16, 8),
            (1, 1) => (32, 8),
            (1, 2) => (32, 16),
            (1, _) => (64, 32),
            (2, 0) => (8, 16),
            (2, 1) => (8, 32),
            (2, 2) => (16, 32),
            (2, _) => (32, 64),
            _ => return None,
        })
    }
    /// Whether the object is drawn in an area twice its size, so that it can rotate without being
    /// cut off. Its position is that of the area.
    pub const fn is_double_size(self) -> bool {
        self.0[0] & 0x300 == 0x300
    }
    /// Whether rotation and scaling apply. Flips do not, then.
    pub const fn is_affine(self) -> bool {
        self.0[0] & 0x100 != 0
    }
    /// Whether the object is mirrored left to right.
    pub const fn flip_x(self) -> bool {
        !self.is_affine() && self.0[1] & 0x1000 != 0
    }
    /// Whether the object is mirrored top to bottom.
    pub const fn flip_y(self) -> bool {
        !self.is_affine() && self.0[1] & 0x2000 != 0
    }
    /// Whether the object uses 256 colours.
    pub const fn is_8bpp(self) -> bool {
        self.0[0] & 0x2000 != 0
    }
    /// The first tile, in units of [`Ncer::tile_step`].
    pub const fn tile(self) -> u16 {
        self.0[2] & 0x3FF
    }
    /// Which 16-colour palette to use.
    pub const fn palette(self) -> u8 {
        (self.0[2] >> 12) as u8
    }
}

impl<B: Bytes> cartnip_core::Probe<B> for Ncer<B> {
    fn probe(src: &B) -> cartnip_core::Confidence {
        use cartnip_core::Confidence;
        match Ncer::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(cartnip_core::Error::BadMagic { .. } | cartnip_core::Error::OutOfBounds { .. }) => {
                Confidence::No
            }
            Err(_) => Confidence::Maybe,
        }
    }
}

/// Adds [`as_ncer`](NcerExt::as_ncer) to any bytes.
pub trait NcerExt: Bytes {
    /// Interprets these bytes as sprite cells.
    #[allow(clippy::wrong_self_convention)]
    fn as_ncer(self) -> Result<Ncer<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> NcerExt for B {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_fields() {
        // 32x16 at (-16, -8), flipped horizontally, tile 5, palette 3.
        let object = Object([0x4000 | 0xF8, 0x8000 | 0x1000 | 0x1F0, 0x3005]);
        assert_eq!((object.x(), object.y()), (-16, -8));
        assert_eq!(object.size(), Some((32, 16)));
        assert!(object.flip_x() && !object.flip_y());
        assert_eq!((object.tile(), object.palette()), (5, 3));
    }
}
