use crate::math::Numbers;
use crate::Name;
use alloc::vec::Vec;
use cartnip_bgr555::Bgr555;
use cartnip_core::{le, Bytes, Error, Result};
use cartnip_nitro3d::Dictionary;

/// How to draw a surface.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Material {
    /// Its name.
    pub name: Name,
    /// The texture, if the file assigns one. Some games assign textures as they run, and name
    /// the material after the texture: see [`texture_name`](Self::texture_name).
    pub texture: Option<Name>,
    /// The palette, if the file assigns one.
    pub palette: Option<Name>,
    /// How much light it reflects.
    pub diffuse: Bgr555,
    /// How much ambient light it reflects.
    pub ambient: Bgr555,
    /// Light it gives off by itself.
    pub emission: Bgr555,
    /// Whether the diffuse colour is also the colour of unlit surfaces.
    pub diffuse_is_vertex_color: bool,
    /// Which of the four lights shine on it, a bit each. None means it is unlit.
    pub lights: u8,
    /// Opacity from 1 to 31. 0 means wireframe.
    pub alpha: u8,
    /// Whether front faces are drawn.
    pub front: bool,
    /// Whether back faces are drawn.
    pub back: bool,
    /// Whether the texture repeats horizontally and vertically, instead of being stretched.
    pub repeat: [bool; 2],
    /// Whether every other repeat is mirrored.
    pub mirror: [bool; 2],
    /// Size of the texture that coordinates were made for.
    pub texture_size: [u16; 2],
    /// What texture coordinates are multiplied by. [`mesh`](crate::Model::mesh) already does it.
    pub texture_scale: [f32; 2],
    /// What is then added to them. [`mesh`](crate::Model::mesh) already does it.
    pub texture_offset: [f32; 2],
}

impl Material {
    /// The assigned texture, or else the material's own name.
    #[must_use]
    pub fn texture_name(&self) -> Name {
        self.texture.unwrap_or(self.name)
    }
}

/// Two offsets, then a dictionary of materials. The offsets lead to the dictionaries of textures
/// and palettes, whose entries list the materials that use them.
pub(crate) fn read_all<B: Bytes>(src: &B) -> Result<Vec<Material>> {
    let mut materials = Vec::new();
    for entry in Dictionary::new(src, 4)?.iter() {
        let (name, entry) = entry?;
        materials.push(read(name, &src.slice_from(entry.u32_at(0)?.into())?)?);
    }
    for (field, is_palette) in [(0, false), (2, true)] {
        for entry in Dictionary::new(src, src.u16_at(field)?.into())?.iter() {
            let (name, entry) = entry?;
            let users = src.slice(entry.u16_at(0)?.into(), entry.u8_at(2)?.into())?;
            for &user in users.read_all()?.iter() {
                let material = materials.get_mut(usize::from(user));
                let material = material.ok_or(Error::Invalid("texture of a missing material"))?;
                if is_palette {
                    material.palette = Some(name);
                } else {
                    material.texture = Some(name);
                }
            }
        }
    }
    Ok(materials)
}

fn read<B: Bytes>(name: Name, src: &B) -> Result<Material> {
    // Mostly values for GPU registers.
    let raw: [u8; 0x24] = src.array_at(0)?;
    let (polygon, texture) = (le::u32(&raw, 0x0C), le::u32(&raw, 0x14));
    let flags = le::u16(&raw, 0x1E);
    let bit = |word: u32, n: u32| word >> n & 1 != 0;
    let color = |at| Bgr555(le::u16(&raw, at) & 0x7FFF);
    // Parts of the texture matrix that do nothing are left out.
    let mut numbers = Numbers::new(src, 0x2C);
    let mut texture_scale = if flags & 2 != 0 {
        [1.0; 2]
    } else {
        numbers.long()?
    };
    if flags & 4 == 0 {
        numbers.skip(4); // rotation
    }
    let mut texture_offset = if flags & 8 != 0 {
        [0.0; 2]
    } else {
        numbers.long()?
    };
    if flags & 1 == 0 {
        (texture_scale, texture_offset) = ([1.0; 2], [0.0; 2]);
    }
    Ok(Material {
        name,
        texture: None,
        palette: None,
        diffuse: color(0x04),
        ambient: color(0x06),
        emission: color(0x0A),
        diffuse_is_vertex_color: raw[0x05] & 0x80 != 0,
        lights: (polygon & 15) as u8,
        alpha: (polygon >> 16 & 31) as u8,
        front: bit(polygon, 7),
        back: bit(polygon, 6),
        repeat: [bit(texture, 16), bit(texture, 17)],
        mirror: [bit(texture, 18), bit(texture, 19)],
        texture_size: [le::u16(&raw, 0x20), le::u16(&raw, 0x22)],
        texture_scale,
        texture_offset,
    })
}
