//! BYAML (`BY` or `YB`), the binary form of YAML that Wii U and Switch games use for tables of
//! settings: a tree of arrays and hashes (name to value) whose leaves are numbers, booleans, text and
//! raw bytes.
//!
//! The file is a 16-byte header, two tables of names (the keys of the hashes and the text values,
//! each stored once) and the nodes. `BY` is big endian and `YB` little endian; both are read.
//!
//! The tree is not built: [`Byaml::root`] gives a [`Value`], and the [`Array`] and [`Hash`](struct@Hash) inside it
//! read their children when they are asked for, as slices of the input. Text is given as bytes
//! (UTF-8 in every file seen), without its zero.
//!
//! # Limits
//!
//! * Versions 1 to 4 are read. A later version (5 to 10) is [`Unsupported`](Error::Unsupported), and
//!   so are the node types that only later versions have (integer-keyed hashes, ordered hashes,
//!   aligned binary, typed arrays, relocated string tables). Any other version or node type is
//!   [`Invalid`](Error::Invalid).
//! * The root is an array, a hash, or nothing (an empty document). A plain value as root is refused,
//!   as both tools this was compared with refuse it.
//! * Containers may point back at their ancestors, so the depth is limited to [`MAX_DEPTH`]: deeper
//!   children are an error instead of an endless walk.
//! * A text is at most 4095 bytes (and its zero). Longer ones are [`Unsupported`](Error::Unsupported), so that many
//!   nodes pointing at one long text cannot each cost its whole length.
//! * Nodes can be shared: two entries may lead to one container, so a file of a few hundred bytes can
//!   describe a tree of billions of nodes. [`Byaml::walk`] visits the whole tree and stops with an error
//!   after 16 nodes for each byte of the file; walking by hand with [`Array::get`] and [`Hash::entry`]
//!   has no such limit.
//! * Looking up a key in a [`Hash`](struct@Hash) compares the keys one by one: the file's order is by the order
//!   of the key table, and is not relied on.
//!
//! # What was checked, and what was not
//!
//! Files written by oead 1.3.0 (Nintendo's BYML code, GPL) in versions 1 to 4 and both byte orders
//! were read by this crate, by oead, and by the `byml` Python package 2.4.5 (a separate parser), and
//! all three gave the same tree: every type of node, empty and nested containers, unicode text, 700
//! keys, arrays of 1 to 300 elements, 60 levels of nesting. Every byte of them was damaged and every
//! length cut, and pairs of extreme words were set together: the result is an error or a tree, never
//! a panic, and a walk over a file whose nodes all point at one long text stays small.
//!
//! Not checked: any file written by something other than oead, any real game file (none was
//! available: no Wii U or Switch game), the node types that oead 1.3.0 does not know, versions above
//! 4, and the text of keys that are not UTF-8. `byml` refuses a big-endian version 1 that oead
//! writes and reads; this crate reads it.
#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use cartnip_core::{Bytes, Confidence, Error, Format, Probe, Result};

/// How deep the containers may nest.
pub const MAX_DEPTH: u16 = 256;

/// The longest text that is read.
const MAX_TEXT: u64 = 0x1000;

const STRING: u8 = 0xA0;
const BINARY: u8 = 0xA1;
const ARRAY: u8 = 0xC0;
const HASH: u8 = 0xC1;
const STRING_TABLE: u8 = 0xC2;

/// A table of texts: the keys of the hashes, or the text values.
#[derive(Debug, Clone, Copy)]
struct Table {
    at: u64,
    count: u32,
}

/// What every node needs to read its children.
#[derive(Debug, Clone, Copy)]
struct Context<B> {
    src: B,
    big: bool,
    keys: Table,
    strings: Table,
}

/// A BYAML file.
#[derive(Debug, Clone, Copy)]
pub struct Byaml<B> {
    context: Context<B>,
    version: u16,
    root: u32,
}

fn word(raw: [u8; 4], big: bool) -> u32 {
    if big {
        u32::from_be_bytes(raw)
    } else {
        u32::from_le_bytes(raw)
    }
}

impl<B: Bytes> Context<B> {
    fn u32_at(&self, at: u64) -> Result<u32> {
        Ok(word(self.src.array_at(at)?, self.big))
    }

    /// The type and the 24-bit count that start a container or a table.
    fn head(&self, at: u64) -> Result<(u8, u32)> {
        let [kind, a, b, c] = self.src.array_at(at)?;
        let count = if self.big {
            u32::from_be_bytes([0, a, b, c])
        } else {
            u32::from_le_bytes([a, b, c, 0])
        };
        Ok((kind, count))
    }

    fn table(&self, at: u32) -> Result<Table> {
        if at == 0 {
            return Ok(Table { at: 0, count: 0 });
        }
        let (kind, count) = self.head(at.into())?;
        if kind != STRING_TABLE {
            return Err(Error::Invalid("string table"));
        }
        // One more offset than there are texts: the end of the last.
        self.src
            .slice(u64::from(at) + 4, (u64::from(count) + 1) * 4)?;
        Ok(Table {
            at: at.into(),
            count,
        })
    }

    /// Text number `index` of a table, without its zero.
    fn text(&self, table: Table, index: u32) -> Result<B> {
        if index >= table.count {
            return Err(Error::Invalid("no such string"));
        }
        let both: [u8; 8] = self.src.array_at(table.at + 4 + u64::from(index) * 4)?;
        let from = word([both[0], both[1], both[2], both[3]], self.big);
        let to = word([both[4], both[5], both[6], both[7]], self.big);
        let len = to
            .checked_sub(from)
            .ok_or(Error::Invalid("string offsets"))?;
        let text = self.src.slice(table.at + u64::from(from), len.into())?;
        if text.size() > MAX_TEXT {
            return Err(Error::Unsupported("string is too long"));
        }
        // One read, however many nodes point here.
        let raw = text.bytes_at(0, text.size())?;
        let end = raw.iter().position(|&byte| byte == 0).unwrap_or(raw.len());
        text.slice(0, end as u64)
    }

    /// The value of a child node: its type, and where the word that holds or leads to it is.
    fn value(&self, kind: u8, at: u64, depth: u16) -> Result<Value<B>> {
        let raw = self.u32_at(at)?;
        let long = || -> Result<u64> {
            let bytes: [u8; 8] = self.src.array_at(raw.into())?;
            Ok(if self.big {
                u64::from_be_bytes(bytes)
            } else {
                u64::from_le_bytes(bytes)
            })
        };
        Ok(match kind {
            STRING => Value::String(self.text(self.strings, raw)?),
            BINARY => {
                let len = self.u32_at(raw.into())?;
                Value::Binary(self.src.slice(u64::from(raw) + 4, len.into())?)
            }
            ARRAY => Value::Array(Array::open(self, raw, depth)?),
            HASH => Value::Hash(Hash::open(self, raw, depth)?),
            0xD0 => Value::Bool(raw != 0),
            0xD1 => Value::Int(raw as i32),
            0xD2 => Value::Float(f32::from_bits(raw)),
            0xD3 => Value::UInt(raw),
            0xD4 => Value::Int64(long()? as i64),
            0xD5 => Value::UInt64(long()?),
            0xD6 => Value::Double(f64::from_bits(long()?)),
            0xFF => Value::Null,
            // Node types of later versions, which this crate does not read.
            0xA2 | 0xC3..=0xC5 | 0xC8 | 0x20 | 0x21 | 0x30 | 0x31 => {
                return Err(Error::Unsupported("node type"))
            }
            _ => return Err(Error::Invalid("node type")),
        })
    }
}

impl<B: Bytes> Format<B> for Byaml<B> {
    fn parse(src: B) -> Result<Self> {
        let header: [u8; 16] = src.array_at(0)?;
        let big = match [header[0], header[1]] {
            [b'B', b'Y'] => true,
            [b'Y', b'B'] => false,
            [a, b] => {
                return Err(Error::BadMagic {
                    expected: *b"BY\0\0",
                    found: [a, b, header[2], header[3]],
                })
            }
        };
        let field = |at: usize| {
            word(
                [header[at], header[at + 1], header[at + 2], header[at + 3]],
                big,
            )
        };
        let version = if big {
            u16::from_be_bytes([header[2], header[3]])
        } else {
            u16::from_le_bytes([header[2], header[3]])
        };
        match version {
            1..=4 => {}
            5..=10 => return Err(Error::Unsupported("version")),
            _ => return Err(Error::Invalid("version")),
        }
        let mut context = Context {
            src,
            big,
            keys: Table { at: 0, count: 0 },
            strings: Table { at: 0, count: 0 },
        };
        context.keys = context.table(field(4))?;
        context.strings = context.table(field(8))?;
        let file = Byaml {
            context,
            version,
            root: field(12),
        };
        // The root must be a container that fits.
        file.root()?;
        Ok(file)
    }
}

impl<B: Bytes> Probe<B> for Byaml<B> {
    /// The magic number is two letters, so `probe_by_magic!` does not fit.
    fn probe(src: &B) -> Confidence {
        match src.array_at::<2>(0) {
            Ok([b'B', b'Y'] | [b'Y', b'B']) => {
                if Self::parse(src.clone()).is_ok() {
                    Confidence::Certain
                } else {
                    Confidence::Likely
                }
            }
            _ => Confidence::No,
        }
    }
}

impl<B: Bytes> Byaml<B> {
    /// The format version, 1 to 4.
    #[must_use]
    pub fn version(&self) -> u16 {
        self.version
    }

    /// Whether the file is big endian (`BY`), as the Wii U writes it.
    #[must_use]
    pub fn is_big_endian(&self) -> bool {
        self.context.big
    }

    /// The top of the tree: an [`Array`] or a [`Hash`](struct@Hash), or `None` for an empty document.
    pub fn root(&self) -> Result<Option<Value<B>>> {
        if self.root == 0 {
            return Ok(None);
        }
        let (kind, _) = self.context.head(self.root.into())?;
        match kind {
            ARRAY => Array::open(&self.context, self.root, 0).map(|a| Some(Value::Array(a))),
            HASH => Hash::open(&self.context, self.root, 0).map(|h| Some(Value::Hash(h))),
            _ => Err(Error::Invalid("root node")),
        }
    }
}

/// The most nodes [`Byaml::walk`] gives, for each byte of the file.
const NODES_PER_BYTE: u64 = 16;

impl<B: Bytes> Byaml<B> {
    /// Every node, parents before their children, in the order of the file. Containers come
    /// as a node of their own, before what is inside them.
    ///
    /// The walk ends with an error if it is deeper than [`MAX_DEPTH`] or gives more than 16 nodes for
    /// each byte of the file (nodes can be shared, see the crate documentation), and after any other
    /// error.
    pub fn walk(&self) -> Result<Walk<B>> {
        let mut walk = Walk {
            stack: Vec::new(),
            left: self.context.src.size().saturating_mul(NODES_PER_BYTE),
            root: None,
            done: false,
        };
        walk.root = self.root()?;
        Ok(walk)
    }
}

/// One node of a walk.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Node<B> {
    /// How many containers it is in: 0 for the root.
    pub depth: u16,
    /// Its name, if it is in a hash.
    pub key: Option<B>,
    /// The node.
    pub value: Value<B>,
}

#[derive(Debug)]
enum Frame<B> {
    Array(Array<B>, usize),
    Hash(Hash<B>, usize),
}

/// The nodes of a file in order, from [`Byaml::walk`].
#[derive(Debug)]
pub struct Walk<B> {
    stack: Vec<Frame<B>>,
    left: u64,
    root: Option<Value<B>>,
    done: bool,
}

impl<B: Bytes> Walk<B> {
    fn enter(&mut self, value: &Value<B>) {
        match value {
            Value::Array(array) => self.stack.push(Frame::Array(array.clone(), 0)),
            Value::Hash(hash) => self.stack.push(Frame::Hash(hash.clone(), 0)),
            _ => {}
        }
    }

    fn step(&mut self) -> Result<Option<Node<B>>> {
        let node = if let Some(root) = self.root.take() {
            Node {
                depth: 0,
                key: None,
                value: root,
            }
        } else {
            let depth = self.stack.len() as u16;
            let (key, value) = match self.stack.last_mut() {
                None => return Ok(None),
                Some(Frame::Array(array, next)) if *next < array.len() => {
                    *next += 1;
                    (None, array.get(*next - 1)?)
                }
                Some(Frame::Hash(hash, next)) if *next < hash.len() => {
                    *next += 1;
                    let (key, value) = hash.entry(*next - 1)?;
                    (Some(key), value)
                }
                Some(_) => {
                    self.stack.pop();
                    return self.step();
                }
            };
            Node { depth, key, value }
        };
        self.left = self
            .left
            .checked_sub(1)
            .ok_or(Error::Invalid("too many nodes for the size of the file"))?;
        self.enter(&node.value);
        Ok(Some(node))
    }
}

impl<B: Bytes> Iterator for Walk<B> {
    type Item = Result<Node<B>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match self.step() {
            Ok(Some(node)) => Some(Ok(node)),
            Ok(None) => None,
            Err(error) => {
                self.done = true;
                Some(Err(error))
            }
        }
    }
}

cartnip_core::ext_trait! {
    /// Adds [`as_byaml`](ByamlExt::as_byaml) to any bytes.
    pub trait ByamlExt {
        /// Interprets these bytes as a BYAML file.
        fn as_byaml -> Byaml;
    }
}

/// A node.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum Value<B> {
    /// No value.
    Null,
    /// A boolean: any nonzero word is true.
    Bool(bool),
    /// A signed 32-bit integer.
    Int(i32),
    /// An unsigned 32-bit integer. Games use these for hashes.
    UInt(u32),
    /// A 32-bit float.
    Float(f32),
    /// A signed 64-bit integer.
    Int64(i64),
    /// An unsigned 64-bit integer.
    UInt64(u64),
    /// A 64-bit float.
    Double(f64),
    /// Text, as bytes without the zero at its end.
    String(B),
    /// Raw bytes.
    Binary(B),
    /// A list of nodes.
    Array(Array<B>),
    /// Nodes by name.
    Hash(Hash<B>),
}

/// A list of nodes.
#[derive(Debug, Clone, Copy)]
pub struct Array<B> {
    context: Context<B>,
    /// Where the types of the elements start.
    types: u64,
    /// Where the words of the elements start.
    words: u64,
    len: u32,
    depth: u16,
}

impl<B: Bytes> Array<B> {
    fn open(context: &Context<B>, at: u32, depth: u16) -> Result<Self> {
        if depth >= MAX_DEPTH {
            return Err(Error::Invalid("nested too deeply"));
        }
        let (kind, len) = context.head(at.into())?;
        if kind != ARRAY {
            return Err(Error::Invalid("array"));
        }
        // The types, padded to four bytes, and then one word for each.
        let types = u64::from(at) + 4;
        let words = (types + u64::from(len)).next_multiple_of(4);
        context.src.slice(words, u64::from(len) * 4)?;
        Ok(Array {
            context: context.clone(),
            types,
            words,
            len,
            depth,
        })
    }

    /// The number of elements.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len as usize
    }

    /// Whether there are no elements.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// An element by index.
    pub fn get(&self, index: usize) -> Result<Value<B>> {
        let index = u32::try_from(index)
            .ok()
            .filter(|&i| i < self.len)
            .ok_or(Error::Invalid("no such element"))?;
        let kind = self.context.src.u8_at(self.types + u64::from(index))?;
        self.context
            .value(kind, self.words + u64::from(index) * 4, self.depth + 1)
    }

    /// The elements in order.
    pub fn iter(&self) -> impl Iterator<Item = Result<Value<B>>> + '_ {
        (0..self.len()).map(|index| self.get(index))
    }
}

/// Nodes by name.
#[derive(Debug, Clone, Copy)]
pub struct Hash<B> {
    context: Context<B>,
    entries: u64,
    len: u32,
    depth: u16,
}

impl<B: Bytes> Hash<B> {
    fn open(context: &Context<B>, at: u32, depth: u16) -> Result<Self> {
        if depth >= MAX_DEPTH {
            return Err(Error::Invalid("nested too deeply"));
        }
        let (kind, len) = context.head(at.into())?;
        if kind != HASH {
            return Err(Error::Invalid("hash"));
        }
        let entries = u64::from(at) + 4;
        context.src.slice(entries, u64::from(len) * 8)?;
        Ok(Hash {
            context: context.clone(),
            entries,
            len,
            depth,
        })
    }

    /// The number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len as usize
    }

    /// Whether there are no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The name of an entry.
    pub fn key(&self, index: usize) -> Result<B> {
        let at = self.entry_at(index)?;
        let [a, b, c, _]: [u8; 4] = self.context.src.array_at(at)?;
        let key = if self.context.big {
            u32::from_be_bytes([0, a, b, c])
        } else {
            u32::from_le_bytes([a, b, c, 0])
        };
        self.context.text(self.context.keys, key)
    }

    fn entry_at(&self, index: usize) -> Result<u64> {
        u32::try_from(index)
            .ok()
            .filter(|&i| i < self.len)
            .map(|i| self.entries + u64::from(i) * 8)
            .ok_or(Error::Invalid("no such entry"))
    }

    /// The value of an entry.
    pub fn value(&self, index: usize) -> Result<Value<B>> {
        let at = self.entry_at(index)?;
        let kind = self.context.src.u8_at(at + 3)?;
        self.context.value(kind, at + 4, self.depth + 1)
    }

    /// An entry: its name and its value.
    pub fn entry(&self, index: usize) -> Result<(B, Value<B>)> {
        Ok((self.key(index)?, self.value(index)?))
    }

    /// The entries in the order of the file.
    pub fn iter(&self) -> impl Iterator<Item = Result<(B, Value<B>)>> + '_ {
        (0..self.len()).map(|index| self.entry(index))
    }

    /// The value with this name, if there is one. The first if a name is there twice.
    pub fn get(&self, name: &[u8]) -> Result<Option<Value<B>>> {
        for index in 0..self.len() {
            let key = self.key(index)?;
            if *key.read_all()? == *name {
                return self.value(index).map(Some);
            }
        }
        Ok(None)
    }
}
