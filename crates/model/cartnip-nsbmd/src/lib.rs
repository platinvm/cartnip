//! NSBMD, the DS model.
//!
//! A [`Model`] has nodes (a skeleton), materials, and shapes, which are lists of GPU commands.
//! A small program ties them together, and [`Model::mesh`] runs it to get plain triangles.
//!
//! Textures are left alone: [`Material`] only names them. Look them up in [`Nsbmd::textures`] or,
//! if the game keeps them elsewhere, in an NSBTX file.
//!
//! # What was checked
//!
//! The triangles of the synthetic `model.nsbmd` match romkit's renderer bit for bit, and damaged
//! or cut copies of it give errors, never panics. Not checked against anything independent: the
//! skeleton and materials on their own, models that use features the file does not have (the
//! program commands for billboards and reflections are skipped). Real files were only smoke-tested, read
//! only: all 2,995 NSBMD files of Pokemon Black, HeartGold and Platinum give a mesh, which compared
//! with nothing, and none of them uses a matrix command that is refused below.
//!
//! A model that draws without end is stopped at 2 million vertices, however small the file is. A
//! vertex takes 36 bytes, and the strip being built is held next to the triangles already made, so
//! this can use about 150 MB, plus the commands of a shape, which are limited to 64 MiB in all.
//! A test with a 6 MB file measured 113 MB.
//!
//! # Matrix commands in a shape
//!
//! The matrix commands inside a shape's display list are either applied, skipped, or refused with
//! [`Error::Unsupported`], because skipping one that moves the
//! model would give a model in the wrong place without saying so:
//!
//! - Applied: `MTX_RESTORE` (0x14), `MTX_IDENTITY` (0x15), `MTX_SCALE` (0x1B) and `MTX_TRANS`
//!   (0x1C).
//! - Skipped, because they do not change the geometry: `MTX_MODE` (0x10) when it selects the
//!   position or position-vector matrix (1 or 2), and every command about colour, lighting,
//!   textures and polygon attributes.
//! - Refused: `MTX_MODE` selecting the projection or texture matrix (0 or 3), `MTX_PUSH`,
//!   `MTX_POP` and `MTX_STORE` (0x11 to 0x13), which change the stack that a later restore reads,
//!   and `MTX_LOAD` and `MTX_MULT` in their 4x4, 4x3 and 3x3 forms (0x16 to 0x1A).
//!
//! None of those 2,995 real models uses a refused command, but other games may, and they would be
//! refused even where a game draws them correctly.
//!
//! ```no_run
//! use cartnip_nsbmd::NsbmdExt;
//!
//! let file = std::fs::read("house.nsbmd").unwrap();
//! for model in file.as_nsbmd()?.models()? {
//!     for group in model?.mesh()?.groups {
//!         println!("{} triangles", group.vertices.len() / 3);
//!     }
//! }
//! # Ok::<(), cartnip_core::Error>(())
//! ```
#![no_std]

extern crate alloc;

mod material;
mod math;
mod mesh;

pub use cartnip_nitro3d::Name;
pub use cartnip_nsbtx as nsbtx;
pub use material::Material;
pub use math::Matrix;
pub use mesh::{Group, Mesh, Vertex};

use alloc::vec::Vec;
use cartnip_core::{le, Bytes, Confidence, Error, Format, Probe, Result};
use cartnip_nitro3d::{fx16, fx32, Dictionary, Nitro3d};
use cartnip_nsbtx::Tex0;

/// A model file.
#[derive(Debug, Clone, Copy)]
pub struct Nsbmd<B> {
    models: B,
    textures: Option<Tex0<B>>,
}

impl<B: Bytes> Format<B> for Nsbmd<B> {
    fn parse(src: B) -> Result<Self> {
        let file = Nitro3d::open(src, b"BMD0")?;
        let models = file
            .find(b"MDL0")?
            .ok_or(Error::Invalid("NSBMD has no MDL0 block"))?;
        Dictionary::new(&models, 8)?;
        let textures = file.find(b"TEX0")?.map(Bytes::parse_as).transpose()?;
        Ok(Nsbmd { models, textures })
    }
}

impl<B: Bytes> Probe<B> for Nsbmd<B> {
    fn probe(src: &B) -> Confidence {
        match Nsbmd::parse(src.clone()) {
            Ok(_) => Confidence::Certain,
            Err(_) => Confidence::No,
        }
    }
}

impl<B: Bytes> Nsbmd<B> {
    /// The models. Most files have one.
    pub fn models(&self) -> Result<impl ExactSizeIterator<Item = Result<Model<B>>> + '_> {
        let models = Dictionary::new(&self.models, 8)?;
        Ok((0..models.len()).map(move |i| {
            let at = u64::from(models.get(i)?.u32_at(0)?);
            let size = self.models.u32_at(at)?;
            Model::new(models.name(i)?, self.models.slice(at, size.into())?)
        }))
    }

    /// The textures, unless the game keeps them in a separate file.
    pub fn textures(&self) -> Option<&Tex0<B>> {
        self.textures.as_ref()
    }
}

/// One model.
#[derive(Debug, Clone, Copy)]
pub struct Model<B> {
    src: B,
    name: Name,
    head: [u8; 0x40],
}

/// A transform in a model's skeleton, relative to its parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Node {
    /// Its name.
    pub name: Name,
    /// Where it puts things, for column vectors: `matrix * vertex`.
    pub transform: Matrix,
}

/// A list of GPU commands that draws polygons.
#[derive(Debug, Clone, Copy)]
pub struct Shape<B> {
    /// Its name.
    pub name: Name,
    /// The commands as stored.
    pub commands: B,
}

impl<B: Bytes> Model<B> {
    fn new(name: Name, src: B) -> Result<Self> {
        Ok(Model {
            name,
            head: src.array_at(0)?,
            src,
        })
    }

    /// Its name.
    pub fn name(&self) -> Name {
        self.name
    }

    /// What stored positions have to be multiplied by. [`mesh`](Self::mesh) already does it.
    pub fn scale(&self) -> f32 {
        fx32(le::u32(&self.head, 0x1C))
    }

    fn inverse_scale(&self) -> f32 {
        fx32(le::u32(&self.head, 0x20))
    }

    /// The box around the model: its lowest corner and its size.
    pub fn bounding_box(&self) -> ([f32; 3], [f32; 3]) {
        let scale = fx32(le::u32(&self.head, 0x38));
        let read = |at| core::array::from_fn(|i| fx16(le::u16(&self.head, at + i * 2)) * scale);
        (read(0x2C), read(0x32))
    }

    fn offset(&self, field: usize) -> u64 {
        le::u32(&self.head, field).into()
    }

    /// The skeleton.
    pub fn nodes(&self) -> Result<Vec<Node>> {
        let nodes = Dictionary::new(&self.src, 0x40)?;
        let node = |entry: Result<(Name, B)>| {
            let (name, entry) = entry?;
            let data = self.src.slice_from(0x40 + u64::from(entry.u32_at(0)?))?;
            Ok(Node {
                name,
                transform: math::node_transform(&data)?,
            })
        };
        nodes.iter().map(node).collect()
    }

    /// The materials, with the names of their textures and palettes.
    pub fn materials(&self) -> Result<Vec<Material>> {
        material::read_all(&self.src.slice_from(self.offset(0x08))?)
    }

    /// The shapes.
    pub fn shapes(&self) -> Result<Vec<Shape<B>>> {
        let src = self.src.slice_from(self.offset(0x0C))?;
        let shape = |entry: Result<(Name, B)>| {
            let (name, entry) = entry?;
            let shape = src.slice_from(entry.u32_at(0)?.into())?;
            let commands = shape.slice(shape.u32_at(8)?.into(), shape.u32_at(12)?.into())?;
            Ok(Shape { name, commands })
        };
        Dictionary::new(&src, 0)?.iter().map(shape).collect()
    }

    /// The program that says which shape to draw with which material and transform.
    fn program(&self) -> Result<B> {
        self.src.slice_from(self.offset(0x04))
    }

    fn inverse_binds(&self) -> Result<B> {
        self.src.slice_from(self.offset(0x10))
    }

    /// The model as triangles, in its rest pose.
    pub fn mesh(&self) -> Result<Mesh> {
        mesh::build(self)
    }
}

/// Adds [`as_nsbmd`](NsbmdExt::as_nsbmd) to any bytes.
pub trait NsbmdExt: Bytes {
    /// Interprets these bytes as a model file.
    #[allow(clippy::wrong_self_convention)]
    fn as_nsbmd(self) -> Result<Nsbmd<Self>> {
        self.parse_as()
    }
}

impl<B: Bytes> NsbmdExt for B {}
