use crate::math::{multiply, scaling, transform, IDENTITY};
use crate::{Material, Matrix, Model, Node};
use alloc::{vec, vec::Vec};
use cartnip_bgr555::Bgr555;
use cartnip_core::{le, Bytes, Error, Result};
use cartnip_nitro3d::{fx16, fx32};

/// Triangles, grouped by material.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct Mesh {
    /// The groups, in the order they are first drawn.
    pub groups: Vec<Group>,
}

/// The triangles that share a material.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Group {
    /// Index of the material in [`Model::materials`].
    pub material: Option<usize>,
    /// Three vertices per triangle.
    pub vertices: Vec<Vertex>,
}

/// A corner of a triangle.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Vertex {
    /// Position.
    pub position: [f32; 3],
    /// Which way the surface faces. Zero if the model does not say.
    pub normal: [f32; 3],
    /// Texture coordinates, from (0, 0) at the top left to (1, 1) at the bottom right.
    pub uv: [f32; 2],
    /// Colour, multiplied with the texture. White for lit surfaces.
    pub color: [u8; 3],
}

const STACK: usize = 32;
const WHITE: [u8; 3] = [255; 3];
/// Programs can draw a shape any number of times, so what they produce and how much they read
/// is limited. Real models stay far below.
const MAX_VERTICES: usize = 1 << 21;
const MAX_COMMAND_BYTES: usize = 1 << 26;

const TRUNCATED: Error = Error::Invalid("model commands end too early");
const MATRIX_MODE: Error = Error::Unsupported("shape selects the projection or texture matrix");
const MATRIX_COMMAND: Error =
    Error::Unsupported("shape changes the matrix stack or loads a matrix");
const TOO_MANY: Error = Error::Unsupported("model has too many vertices");

struct Cursor<'a>(&'a [u8]);

impl Cursor<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk().ok_or(TRUNCATED)?;
        self.0 = rest;
        Ok(*head)
    }

    fn byte(&mut self) -> Result<u8> {
        self.take::<1>().map(|[b]| b)
    }

    /// Reads a position in the matrix stack.
    fn slot(&mut self) -> Result<usize> {
        self.byte().map(|b| usize::from(b) % STACK)
    }

    fn slot_if(&mut self, present: bool) -> Result<Option<usize>> {
        present.then(|| self.slot()).transpose()
    }
}

pub(crate) fn build<B: Bytes>(model: &Model<B>) -> Result<Mesh> {
    let (nodes, materials, shapes) = (model.nodes()?, model.materials()?, model.shapes()?);
    let (program, binds) = (model.program()?, model.inverse_binds()?);
    let program = program.read_all()?;
    let mut program = Cursor(&program);

    let mut groups: Vec<Group> = Vec::new();
    let mut stack = [IDENTITY; STACK];
    let mut current = IDENTITY;
    let mut material = None;
    let (mut vertices, mut read) = (0, 0);
    while !program.0.is_empty() {
        let opcode = program.byte()?;
        // For nodes, these add a stack slot to save the result to and one to start from.
        let (save, load) = (opcode & 0x20 != 0, opcode & 0x40 != 0);
        match opcode & 0x1F {
            0x00 => {}
            0x01 => break,
            0x02 => drop_bytes(program.take::<2>()?), // node visibility
            0x03 => current = stack[program.slot()?],
            0x04 => material = Some(usize::from(program.byte()?)).filter(|&m| m < materials.len()),
            0x05 => {
                let shape = shapes.get(usize::from(program.byte()?));
                let shape = shape.ok_or(Error::Invalid("model draws a missing shape"))?;
                let index = match groups.iter().position(|g| g.material == material) {
                    Some(index) => index,
                    None => {
                        groups.push(Group {
                            material,
                            vertices: Vec::new(),
                        });
                        groups.len() - 1
                    }
                };
                let out = &mut groups[index].vertices;
                let before = out.len();
                let commands = shape.commands.read_all()?;
                read += commands.len();
                if read > MAX_COMMAND_BYTES {
                    return Err(Error::Unsupported("model draws too much"));
                }
                let state = State::new(material.map(|m| &materials[m]));
                let limit = before + (MAX_VERTICES - vertices);
                draw(Cursor(&commands), state, &mut current, &stack, out, limit)?;
                vertices += out.len() - before;
            }
            kind @ 0x06..=0x08 => {
                // 6 is a node, with its parent and an unused byte. 7 and 8 turn towards the
                // camera, which a still model cannot do, so they are left as they are.
                let node = usize::from(program.byte()?);
                if kind == 0x06 {
                    drop_bytes(program.take::<2>()?);
                }
                let save = program.slot_if(save)?;
                if let Some(slot) = program.slot_if(load)? {
                    current = stack[slot];
                }
                if kind == 0x06 {
                    let node: &Node = nodes
                        .get(node)
                        .ok_or(Error::Invalid("model uses a missing node"))?;
                    current = multiply(&current, &node.transform);
                }
                if let Some(slot) = save {
                    stack[slot] = current;
                }
            }
            0x09 => {
                let slot = program.slot()?;
                current = blend(&mut program, &stack, &binds)?;
                stack[slot] = current;
            }
            0x0A => drop_bytes(program.take::<8>()?), // a direct call, not seen in models
            0x0B => {
                let scale = if save {
                    model.inverse_scale()
                } else {
                    model.scale()
                };
                current = multiply(&current, &scaling([scale; 3]));
            }
            0x0C | 0x0D => drop_bytes(program.take::<2>()?), // reflections
            _ => return Err(Error::Invalid("unknown model command")),
        }
    }
    groups.retain(|group| !group.vertices.is_empty());
    Ok(Mesh { groups })
}

fn drop_bytes<const N: usize>(_: [u8; N]) {}

/// Skinning: the weighted sum of several matrices, each after undoing its node's rest pose.
fn blend<B: Bytes>(program: &mut Cursor<'_>, stack: &[Matrix; STACK], binds: &B) -> Result<Matrix> {
    let mut sum = [[0.0; 4]; 4];
    for _ in 0..program.byte()? {
        let from = stack[program.slot()?];
        let node = u64::from(program.byte()?);
        let weight = f32::from(program.byte()?) / 256.0;
        // 4 rows of 3 for row vectors, followed by 3 rows of 3 for normals.
        let raw: [u8; 48] = binds.array_at(node * (12 + 9) * 4)?;
        let mut bind = IDENTITY;
        for (row, out) in bind[..3].iter_mut().enumerate() {
            for (column, out) in out.iter_mut().enumerate() {
                *out = fx32(le::u32(&raw, (column * 3 + row) * 4));
            }
        }
        let term = multiply(&from, &bind);
        for (sum, term) in sum.iter_mut().flatten().zip(term.iter().flatten()) {
            *sum += weight * term;
        }
    }
    Ok(sum)
}

/// What a shape is drawn with, besides its own commands.
struct State {
    color: [u8; 3],
    texture_size: [f32; 2],
    scale: [f32; 2],
    offset: [f32; 2],
    /// Lit surfaces get their colour from the lights, and ignore the one in the commands.
    lit: bool,
}

impl State {
    fn new(material: Option<&Material>) -> Self {
        let plain = State {
            color: WHITE,
            texture_size: [1.0; 2],
            scale: [1.0; 2],
            offset: [0.0; 2],
            lit: false,
        };
        let Some(m) = material else { return plain };
        let lit = m.lights != 0;
        State {
            color: if m.diffuse_is_vertex_color && !lit {
                m.diffuse.to_rgb8()
            } else {
                WHITE
            },
            texture_size: m.texture_size.map(|size| f32::from(size.max(1))),
            scale: m.texture_scale,
            offset: m.texture_offset,
            lit,
        }
    }
}

/// Runs GPU commands. They come as four command bytes followed by the parameters of all four.
/// Fails before `out` grows past `limit` vertices.
fn draw(
    mut list: Cursor<'_>,
    state: State,
    current: &mut Matrix,
    stack: &[Matrix; STACK],
    out: &mut Vec<Vertex>,
    limit: usize,
) -> Result<()> {
    let mut vertex = Vertex {
        position: [0.0; 3],
        normal: [0.0; 3],
        uv: [0.0; 2],
        color: state.color,
    };
    // Before the transform: some commands only change part of the last position.
    let mut position = [0.0f32; 3];
    let mut kind = 0;
    let mut strip: Vec<Vertex> = vec![];
    while list.0.len() >= 4 {
        for opcode in list.take::<4>()? {
            let count = match opcode {
                0x00 | 0x11 | 0x15 | 0x41 => 0,
                0x10 | 0x12..=0x14 | 0x20..=0x22 | 0x24..=0x2B | 0x30..=0x33 | 0x40 => 1,
                0x23 => 2,
                0x1B | 0x1C => 3,
                0x1A => 9,
                0x17 | 0x19 => 12,
                0x16 | 0x18 => 16,
                0x34 => 32,
                _ => return Err(Error::Invalid("unknown GPU command")),
            };
            let mut params = [0u32; 32];
            for param in &mut params[..count] {
                *param = u32::from_le_bytes(list.take()?);
            }
            let p = params[0];
            let halves = [p as u16, (p >> 16) as u16];
            match opcode {
                // MTX_MODE: position (1) and position-vector (2) are what the matrix commands
                // below work on. Projection and texture matrices are not modelled, so the
                // commands after them would be applied to the wrong matrix.
                0x10 if !matches!(p & 3, 1 | 2) => return Err(MATRIX_MODE),
                // PUSH, POP and STORE change the matrix stack that a later RESTORE reads, and
                // LOAD and MULT replace or scale the current matrix by a matrix that is not
                // decoded here. Skipping them would give a model in the wrong place.
                0x11..=0x13 | 0x16..=0x1A => return Err(MATRIX_COMMAND),
                0x14 => *current = stack[p as usize % STACK],
                0x15 => *current = IDENTITY,
                0x1B => {
                    *current = multiply(
                        current,
                        &scaling([fx32(p), fx32(params[1]), fx32(params[2])]),
                    )
                }
                0x1C => {
                    let mut translation = IDENTITY;
                    for (row, &param) in translation.iter_mut().zip(&params[..3]) {
                        row[3] = fx32(param);
                    }
                    *current = multiply(current, &translation);
                }
                0x20 if !state.lit => vertex.color = Bgr555(halves[0]).to_rgb8(),
                0x30 if !state.lit && p & 0x8000 != 0 => vertex.color = Bgr555(halves[0]).to_rgb8(),
                0x21 => vertex.normal = transform(current, packed(p, 512.0), 0.0),
                0x22 => {
                    vertex.uv = core::array::from_fn(|i| {
                        f32::from(halves[i] as i16) / 16.0 / state.texture_size[i] * state.scale[i]
                            + state.offset[i]
                    })
                }
                0x23..=0x28 => {
                    match opcode {
                        0x23 => position = [halves[0], halves[1], params[1] as u16].map(fx16),
                        0x24 => position = packed(p, 64.0),
                        0x28 => {
                            for (value, step) in position.iter_mut().zip(packed(p, 4096.0)) {
                                *value += step;
                            }
                        }
                        _ => {
                            let (a, b) = [(0, 1), (0, 2), (1, 2)][usize::from(opcode - 0x25)];
                            position[a] = fx16(halves[0]);
                            position[b] = fx16(halves[1]);
                        }
                    }
                    vertex.position = transform(current, position, 1.0);
                    // A strip of more than 3 vertices beyond the limit would produce more
                    // triangles than the limit allows when it ends, so it is refused now instead
                    // of after it has used the memory.
                    if strip.len() >= limit.saturating_sub(out.len()) + 3 {
                        return Err(TOO_MANY);
                    }
                    strip.push(vertex);
                }
                0x40 | 0x41 => {
                    triangles(kind, &strip, out, limit)?;
                    strip.clear();
                    if opcode == 0x40 {
                        kind = p & 3;
                    }
                }
                _ => {}
            }
        }
    }
    triangles(kind, &strip, out, limit)
}

/// Three signed 10-bit numbers.
fn packed(word: u32, one: f32) -> [f32; 3] {
    [22, 12, 2].map(|shift| ((word << shift) as i32 >> 22) as f32 / one)
}

/// Splits separate triangles (0), quads (1), triangle strips (2) and quad strips (3).
fn triangles(kind: u32, v: &[Vertex], out: &mut Vec<Vertex>, limit: usize) -> Result<()> {
    let count = match kind {
        0 => v.len() / 3 * 3,
        1 => v.len() / 4 * 6,
        2 => v.len().saturating_sub(2) * 3,
        _ => (v.len() / 2).saturating_sub(1) * 6,
    };
    if out.len() + count > limit {
        return Err(TOO_MANY);
    }
    out.reserve(count);
    match kind {
        0 => out.extend(&v[..v.len() / 3 * 3]),
        1 => v
            .chunks_exact(4)
            .for_each(|q| out.extend([q[0], q[1], q[2], q[0], q[2], q[3]])),
        2 => v.windows(3).enumerate().for_each(|(i, t)| {
            // Every other triangle is the other way round.
            out.extend(if i % 2 == 0 {
                [t[0], t[1], t[2]]
            } else {
                [t[1], t[0], t[2]]
            })
        }),
        _ => {
            (v.windows(4).step_by(2)).for_each(|q| out.extend([q[0], q[1], q[3], q[0], q[3], q[2]]))
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_is_exact_for_every_kind() {
        let vertex = Vertex {
            position: [0.0; 3],
            normal: [0.0; 3],
            uv: [0.0; 2],
            color: WHITE,
        };
        for kind in 0..4 {
            for len in 0..12 {
                let strip = vec![vertex; len];
                let mut out = Vec::new();
                triangles(kind, &strip, &mut out, usize::MAX).unwrap();
                let count = out.len();
                out.clear();
                assert!(triangles(kind, &strip, &mut out, count).is_ok());
                assert_eq!(out.len(), count);
                if count > 0 {
                    assert!(triangles(kind, &strip, &mut Vec::new(), count - 1).is_err());
                }
            }
        }
    }
}
