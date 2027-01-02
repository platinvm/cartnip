//! AAMP, the parameter archives of the Wii U and Switch: settings of actors, effects and the like, as a
//! tree of lists, each with lists and objects, and each object with parameters (a boolean, a number, a
//! vector, a colour, a string, a buffer, ...).
//!
//! Lists, objects and parameters have no names in the file, only the CRC-32 of the name. [`crc32`]
//! gives the hash of a name, and the lookups by name ([`List::list`], [`List::object`],
//! [`Object::parameter`]) hash it and compare. The names themselves are in the game's code, not here.
//!
//! The tree is not built: a [`List`], [`Object`] or [`Parameter`] reads its children when it is asked
//! for them, and values are read when [`Parameter::value`] is called, with texts and buffers as slices
//! of the input.
//!
//! # Limits
//!
//! * Version 2, little endian, UTF-8 only. Version 1 and big-endian or UTF-16 files are
//!   [`Unsupported`](Error::Unsupported).
//! * Lists may share their children, or lead back to themselves, so the depth is limited to
//!   [`MAX_DEPTH`], and [`Aamp::walk`] stops with an error after 16 nodes for each byte of the file.
//! * A string longer than 4095 bytes (only the strings that have no fixed size can be) is
//!   [`Unsupported`](Error::Unsupported).
//! * Looking up a name compares the hashes one by one.
//!
//! # What was checked, and what was not
//!
//! Files written by oead 1.3.0 (Nintendo's parameter archive code, GPL) were read by this crate, by oead
//! and by the `aamp` Python package 1.4.1 (a separate parser), and all three gave the same tree: every
//! type of parameter, nested lists, 120 lists, 300 parameters in one object, empty lists, objects and
//! buffers, strings of up to 4000 bytes. Every byte of them was damaged and every length cut, and pairs
//! of extreme words were set together: the result is an error or a tree, never a panic.
//!
//! Not checked: any file not written by oead, any real game file (none was available: no Wii U or
//! Switch game), version 1, and Switch files. oead 1.3.0 writes a file that nobody can read when two
//! buffers hold the same items, so no such file is among the fixtures. The hash of a name was compared
//! with zlib's on the names of the fixtures, not on the names a game uses.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{le, Bytes, Error, Format, Result};

/// How deep the lists may nest.
pub const MAX_DEPTH: u16 = 256;

/// The longest string without a fixed size that is read.
const MAX_TEXT: u64 = 0x1000;

/// The size of the header, where the type text starts.
const HEADER: u64 = 0x30;

/// The most nodes [`Aamp::walk`] gives, for each byte of the file.
const NODES_PER_BYTE: u64 = 16;

/// The hash of `param_root`, which every file's first list has.
const PARAM_ROOT: u32 = 0xA4F6_CB6C;

/// The CRC-32 (the one of zlib and PNG) of some bytes, with which names are stored.
///
/// ```
/// assert_eq!(cartnip_aamp::crc32(b"param_root"), 0xA4F6_CB6C);
/// ```
#[must_use]
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

/// An AAMP file.
#[derive(Debug, Clone, Copy)]
pub struct Aamp<B> {
    src: B,
    data_version: u32,
    kind: (u64, u64),
    root: List<B>,
}

impl<B: Bytes> Format<B> for Aamp<B> {
    fn parse(src: B) -> Result<Self> {
        src.expect_magic(0, b"AAMP")?;
        let header: [u8; 0x30] = src.array_at(0)?;
        match le::u32(&header, 4) {
            2 => {}
            1 => return Err(Error::Unsupported("version")),
            _ => return Err(Error::Invalid("version")),
        }
        let flags = le::u32(&header, 8);
        if flags & 1 == 0 {
            return Err(Error::Unsupported("big endian"));
        }
        if flags & 2 == 0 {
            return Err(Error::Unsupported("encoding"));
        }
        let to_root = u64::from(le::u32(&header, 0x14));
        // The text of the type runs up to the root list.
        if to_root > MAX_TEXT {
            return Err(Error::Unsupported("type text is too long"));
        }
        let root = List::open(&src, HEADER + to_root, 0)?;
        if root.name != PARAM_ROOT {
            return Err(Error::Invalid("root list"));
        }
        Ok(Aamp {
            data_version: le::u32(&header, 0x10),
            kind: (HEADER, to_root),
            src,
            root,
        })
    }
}

cartnip_core::probe_by_magic!(Aamp, b"AAMP");

impl<B: Bytes> Aamp<B> {
    /// The version of the data, which the game defines (usually 0), not of the format.
    #[must_use]
    pub fn data_version(&self) -> u32 {
        self.data_version
    }

    /// The type of the data, usually `xml`, without the zero at its end.
    pub fn kind(&self) -> Result<B> {
        let text = self.src.slice(self.kind.0, self.kind.1)?;
        let raw = text.bytes_at(0, text.size())?;
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        text.slice(0, end as u64)
    }

    /// The first list, `param_root`, which holds everything.
    #[must_use]
    pub fn root(&self) -> List<B> {
        self.root.clone()
    }

    /// Every list, object and parameter, parents before their children, lists before objects.
    ///
    /// The walk ends with an error if it is deeper than [`MAX_DEPTH`] or gives more than 16 nodes for
    /// each byte of the file (lists can be shared), and after any other error.
    #[must_use]
    pub fn walk(&self) -> Walk<B> {
        Walk {
            stack: Vec::new(),
            left: self.src.size().saturating_mul(NODES_PER_BYTE),
            root: Some(self.root.clone()),
            done: false,
        }
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_aamp`](AampExt::as_aamp) to any bytes.
    pub trait AampExt {
        /// Interprets these bytes as an AAMP file.
        fn as_aamp -> Aamp;
    }
}

/// A list: more lists, and objects.
#[derive(Debug, Clone, Copy)]
pub struct List<B> {
    src: B,
    name: u32,
    lists: u64,
    list_count: u16,
    objects: u64,
    object_count: u16,
    depth: u16,
}

impl<B: Bytes> List<B> {
    fn open(src: &B, at: u64, depth: u16) -> Result<Self> {
        if depth >= MAX_DEPTH {
            return Err(Error::Invalid("nested too deeply"));
        }
        let raw: [u8; 12] = src.array_at(at)?;
        let (list_count, object_count) = (le::u16(&raw, 6), le::u16(&raw, 10));
        let lists = at + u64::from(le::u16(&raw, 4)) * 4;
        let objects = at + u64::from(le::u16(&raw, 8)) * 4;
        src.slice(lists, u64::from(list_count) * 12)?;
        src.slice(objects, u64::from(object_count) * 8)?;
        Ok(List {
            src: src.clone(),
            name: le::u32(&raw, 0),
            lists,
            list_count,
            objects,
            object_count,
            depth,
        })
    }

    /// The hash of the name, see [`crc32`].
    #[must_use]
    pub fn name(&self) -> u32 {
        self.name
    }

    /// The number of lists in it.
    #[must_use]
    pub fn list_count(&self) -> usize {
        self.list_count.into()
    }

    /// The number of objects in it.
    #[must_use]
    pub fn object_count(&self) -> usize {
        self.object_count.into()
    }

    /// A list in it, by index.
    pub fn list_at(&self, index: usize) -> Result<List<B>> {
        if index >= self.list_count() {
            return Err(Error::Invalid("no such list"));
        }
        List::open(&self.src, self.lists + index as u64 * 12, self.depth + 1)
    }

    /// An object in it, by index.
    pub fn object_at(&self, index: usize) -> Result<Object<B>> {
        if index >= self.object_count() {
            return Err(Error::Invalid("no such object"));
        }
        Object::open(&self.src, self.objects + index as u64 * 8)
    }

    /// The list whose name has this hash, if there is one.
    pub fn list_by_hash(&self, hash: u32) -> Result<Option<List<B>>> {
        for index in 0..self.list_count() {
            if self.src.u32_at(self.lists + index as u64 * 12)? == hash {
                return self.list_at(index).map(Some);
            }
        }
        Ok(None)
    }

    /// The object whose name has this hash, if there is one.
    pub fn object_by_hash(&self, hash: u32) -> Result<Option<Object<B>>> {
        for index in 0..self.object_count() {
            if self.src.u32_at(self.objects + index as u64 * 8)? == hash {
                return self.object_at(index).map(Some);
            }
        }
        Ok(None)
    }

    /// The list with this name, if there is one.
    pub fn list(&self, name: &str) -> Result<Option<List<B>>> {
        self.list_by_hash(crc32(name.as_bytes()))
    }

    /// The object with this name, if there is one.
    pub fn object(&self, name: &str) -> Result<Option<Object<B>>> {
        self.object_by_hash(crc32(name.as_bytes()))
    }
}

/// An object: parameters.
#[derive(Debug, Clone, Copy)]
pub struct Object<B> {
    src: B,
    name: u32,
    params: u64,
    count: u16,
}

impl<B: Bytes> Object<B> {
    fn open(src: &B, at: u64) -> Result<Self> {
        let raw: [u8; 8] = src.array_at(at)?;
        let count = le::u16(&raw, 6);
        let params = at + u64::from(le::u16(&raw, 4)) * 4;
        src.slice(params, u64::from(count) * 8)?;
        Ok(Object {
            src: src.clone(),
            name: le::u32(&raw, 0),
            params,
            count,
        })
    }

    /// The hash of the name, see [`crc32`].
    #[must_use]
    pub fn name(&self) -> u32 {
        self.name
    }

    /// The number of parameters.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count.into()
    }

    /// Whether there are no parameters.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// A parameter by index.
    pub fn parameter_at(&self, index: usize) -> Result<Parameter<B>> {
        if index >= self.len() {
            return Err(Error::Invalid("no such parameter"));
        }
        let at = self.params + index as u64 * 8;
        let raw: [u8; 8] = self.src.array_at(at)?;
        let word = le::u32(&raw, 4);
        Ok(Parameter {
            src: self.src.clone(),
            name: le::u32(&raw, 0),
            data: at + u64::from(word & 0xFF_FFFF) * 4,
            kind: (word >> 24) as u8,
        })
    }

    /// The parameters in order.
    pub fn iter(&self) -> impl Iterator<Item = Result<Parameter<B>>> + '_ {
        (0..self.len()).map(|index| self.parameter_at(index))
    }

    /// The parameter whose name has this hash, if there is one.
    pub fn parameter_by_hash(&self, hash: u32) -> Result<Option<Parameter<B>>> {
        for index in 0..self.len() {
            if self.src.u32_at(self.params + index as u64 * 8)? == hash {
                return self.parameter_at(index).map(Some);
            }
        }
        Ok(None)
    }

    /// The parameter with this name, if there is one.
    pub fn parameter(&self, name: &str) -> Result<Option<Parameter<B>>> {
        self.parameter_by_hash(crc32(name.as_bytes()))
    }
}

/// The kind of a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[allow(missing_docs)]
pub enum Kind {
    Bool,
    F32,
    Int,
    Vec2,
    Vec3,
    Vec4,
    Color,
    String32,
    String64,
    Curve1,
    Curve2,
    Curve3,
    Curve4,
    BufferInt,
    BufferF32,
    String256,
    Quat,
    U32,
    BufferU32,
    BufferBinary,
    StringRef,
}

const KINDS: [Kind; 21] = [
    Kind::Bool,
    Kind::F32,
    Kind::Int,
    Kind::Vec2,
    Kind::Vec3,
    Kind::Vec4,
    Kind::Color,
    Kind::String32,
    Kind::String64,
    Kind::Curve1,
    Kind::Curve2,
    Kind::Curve3,
    Kind::Curve4,
    Kind::BufferInt,
    Kind::BufferF32,
    Kind::String256,
    Kind::Quat,
    Kind::U32,
    Kind::BufferU32,
    Kind::BufferBinary,
    Kind::StringRef,
];

/// A parameter: a name and a value.
#[derive(Debug, Clone, Copy)]
pub struct Parameter<B> {
    src: B,
    name: u32,
    data: u64,
    kind: u8,
}

impl<B: Bytes> Parameter<B> {
    /// The hash of the name, see [`crc32`].
    #[must_use]
    pub fn name(&self) -> u32 {
        self.name
    }

    /// What kind of value it holds.
    pub fn kind(&self) -> Result<Kind> {
        KINDS
            .get(usize::from(self.kind))
            .copied()
            .ok_or(Error::Invalid("parameter type"))
    }

    /// The value.
    pub fn value(&self) -> Result<Value<B>> {
        let at = self.data;
        let floats = |n: usize| -> Result<[f32; 4]> {
            let mut raw = [0; 16];
            self.src.read_at(at, &mut raw[..n * 4])?;
            Ok(core::array::from_fn(|i| {
                f32::from_bits(le::u32(&raw, i * 4))
            }))
        };
        let fixed = |len: u64| -> Result<B> {
            let field = self.src.slice(at, len)?;
            let raw = field.bytes_at(0, len)?;
            let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            field.slice(0, end as u64)
        };
        let count = || self.src.u32_at(at.wrapping_sub(4));
        let buffer = |width: u64| -> Result<B> {
            // The count is in the four bytes before the data.
            let len = u64::from(count()?) * width;
            self.src.slice(at, len)
        };
        let curves = |n: u64| -> Result<Value<B>> {
            Ok(Value::Curves(Curves {
                data: self.src.slice(at, n * 0x80)?,
            }))
        };
        Ok(match self.kind()? {
            Kind::Bool => Value::Bool(self.src.u32_at(at)? != 0),
            Kind::F32 => Value::F32(f32::from_bits(self.src.u32_at(at)?)),
            Kind::Int => Value::Int(self.src.u32_at(at)? as i32),
            Kind::Vec2 => {
                let v = floats(2)?;
                Value::Vec2([v[0], v[1]])
            }
            Kind::Vec3 => {
                let v = floats(3)?;
                Value::Vec3([v[0], v[1], v[2]])
            }
            Kind::Vec4 => Value::Vec4(floats(4)?),
            Kind::Color => Value::Color(floats(4)?),
            Kind::Quat => Value::Quat(floats(4)?),
            Kind::String32 => Value::String32(fixed(32)?),
            Kind::String64 => Value::String64(fixed(64)?),
            Kind::String256 => Value::String256(fixed(256)?),
            Kind::Curve1 => curves(1)?,
            Kind::Curve2 => curves(2)?,
            Kind::Curve3 => curves(3)?,
            Kind::Curve4 => curves(4)?,
            Kind::BufferInt => Value::BufferInt(Words(buffer(4)?)),
            Kind::BufferF32 => Value::BufferF32(Words(buffer(4)?)),
            Kind::BufferU32 => Value::BufferU32(Words(buffer(4)?)),
            Kind::BufferBinary => Value::BufferBinary(buffer(1)?),
            Kind::U32 => Value::U32(self.src.u32_at(at)?),
            Kind::StringRef => {
                let rest = self.src.slice_from(at)?;
                let window = rest.size().min(MAX_TEXT);
                let raw = rest.bytes_at(0, window)?;
                match raw.iter().position(|&b| b == 0) {
                    Some(end) => Value::StringRef(rest.slice(0, end as u64)?),
                    None if window == MAX_TEXT => {
                        return Err(Error::Unsupported("string is too long"))
                    }
                    None => return Err(Error::Invalid("string has no end")),
                }
            }
        })
    }
}

/// A value of a parameter.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum Value<B> {
    /// A boolean: any nonzero word is true.
    Bool(bool),
    /// A float.
    F32(f32),
    /// A signed integer.
    Int(i32),
    /// Two floats.
    Vec2([f32; 2]),
    /// Three floats.
    Vec3([f32; 3]),
    /// Four floats.
    Vec4([f32; 4]),
    /// Red, green, blue and alpha.
    Color([f32; 4]),
    /// Text in a field of 32 bytes, without the zeros after it.
    String32(B),
    /// Text in a field of 64 bytes.
    String64(B),
    /// Text in a field of 256 bytes.
    String256(B),
    /// One to four curves.
    Curves(Curves<B>),
    /// Signed integers.
    BufferInt(Words<B>),
    /// Floats.
    BufferF32(Words<B>),
    /// Unsigned integers.
    BufferU32(Words<B>),
    /// Bytes.
    BufferBinary(B),
    /// A quaternion.
    Quat([f32; 4]),
    /// An unsigned integer.
    U32(u32),
    /// Text of any length, up to its zero and without it.
    StringRef(B),
}

/// A buffer of 32-bit words: read each as the type the parameter says.
#[derive(Debug, Clone, Copy)]
pub struct Words<B>(B);

impl<B: Bytes> Words<B> {
    /// The number of words.
    #[must_use]
    pub fn len(&self) -> usize {
        (self.0.size() / 4) as usize
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.size() == 0
    }

    /// A word as an unsigned integer.
    pub fn uint(&self, index: usize) -> Result<u32> {
        if index >= self.len() {
            return Err(Error::Invalid("no such item"));
        }
        self.0.u32_at(index as u64 * 4)
    }

    /// A word as a signed integer.
    pub fn int(&self, index: usize) -> Result<i32> {
        self.uint(index).map(|n| n as i32)
    }

    /// A word as a float.
    pub fn float(&self, index: usize) -> Result<f32> {
        self.uint(index).map(f32::from_bits)
    }
}

/// One to four curves, each of 0x80 bytes.
#[derive(Debug, Clone, Copy)]
pub struct Curves<B> {
    data: B,
}

/// A curve: two words and 30 floats.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Curve {
    /// The first two words.
    pub words: [u32; 2],
    /// The floats.
    pub floats: [f32; 30],
}

impl<B: Bytes> Curves<B> {
    /// The number of curves, 1 to 4.
    #[must_use]
    pub fn len(&self) -> usize {
        (self.data.size() / 0x80) as usize
    }

    /// Whether there are none (never the case).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.data.size() == 0
    }

    /// A curve by index.
    pub fn get(&self, index: usize) -> Result<Curve> {
        if index >= self.len() {
            return Err(Error::Invalid("no such curve"));
        }
        let raw: [u8; 0x80] = self.data.array_at(index as u64 * 0x80)?;
        Ok(Curve {
            words: [le::u32(&raw, 0), le::u32(&raw, 4)],
            floats: core::array::from_fn(|i| f32::from_bits(le::u32(&raw, 8 + i * 4))),
        })
    }
}

/// One node of a walk.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum Node<B> {
    /// A list.
    List(List<B>),
    /// An object.
    Object(Object<B>),
    /// A parameter.
    Parameter(Parameter<B>),
}

/// A node and how many lists it is in.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Item<B> {
    /// How many lists it is in: 0 for the root list.
    pub depth: u16,
    /// The node.
    pub node: Node<B>,
}

#[derive(Debug)]
enum Frame<B> {
    List(List<B>, usize),
    Object(Object<B>, usize),
}

/// The nodes of a file in order, from [`Aamp::walk`].
#[derive(Debug)]
pub struct Walk<B> {
    stack: Vec<Frame<B>>,
    left: u64,
    root: Option<List<B>>,
    done: bool,
}

impl<B: Bytes> Walk<B> {
    fn step(&mut self) -> Result<Option<Item<B>>> {
        let item = loop {
            if let Some(root) = self.root.take() {
                break Item {
                    depth: 0,
                    node: Node::List(root),
                };
            }
            let depth = self.stack.len() as u16;
            match self.stack.last_mut() {
                None => return Ok(None),
                Some(Frame::List(list, next)) if *next < list.list_count() => {
                    *next += 1;
                    let node = Node::List(list.list_at(*next - 1)?);
                    break Item { depth, node };
                }
                Some(Frame::List(list, next))
                    if *next < list.list_count() + list.object_count() =>
                {
                    *next += 1;
                    let node = Node::Object(list.object_at(*next - 1 - list.list_count())?);
                    break Item { depth, node };
                }
                Some(Frame::Object(object, next)) if *next < object.len() => {
                    *next += 1;
                    let node = Node::Parameter(object.parameter_at(*next - 1)?);
                    break Item { depth, node };
                }
                Some(_) => {
                    self.stack.pop();
                }
            }
        };
        self.left = self
            .left
            .checked_sub(1)
            .ok_or(Error::Invalid("too many nodes for the size of the file"))?;
        match &item.node {
            Node::List(list) => self.stack.push(Frame::List(list.clone(), 0)),
            Node::Object(object) => self.stack.push(Frame::Object(object.clone(), 0)),
            Node::Parameter(_) => {}
        }
        Ok(Some(item))
    }
}

impl<B: Bytes> Iterator for Walk<B> {
    type Item = Result<Item<B>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match self.step() {
            Ok(Some(item)) => Some(Ok(item)),
            Ok(None) => None,
            Err(error) => {
                self.done = true;
                Some(Err(error))
            }
        }
    }
}
