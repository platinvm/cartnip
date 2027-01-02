use crate::{Bch, Section};
use alloc::{string::String, vec::Vec};
use cartnip_core::{le, Bytes, Error, Result};

/// The longest name read.
const MAX_NAME: u64 = 0x400;

/// Reads the zero-terminated text at `at`.
pub(crate) fn text<B: Bytes>(src: &B, at: u64) -> Result<String> {
    let window = src.bytes_at(at, MAX_NAME.min(src.size().saturating_sub(at)))?;
    match window.iter().position(|&byte| byte == 0) {
        Some(len) => Ok(String::from_utf8_lossy(&window[..len]).into_owned()),
        None if window.len() as u64 == MAX_NAME => Err(Error::Invalid("name is too long")),
        None => Err(Error::Invalid("name is not terminated")),
    }
}

/// The address of something `offset` bytes into a section, if that is inside the file.
pub(crate) fn inside<B: Bytes>(src: &B, section: Section, offset: u32) -> Result<u64> {
    section
        .start
        .checked_add(u64::from(offset))
        .filter(|&at| at < src.size())
        .ok_or(Error::Invalid("pointer"))
}

/// A dictionary: a list of objects and a tree of their names. Only the list is used for the
/// objects and the nodes, in the same order, for the names.
#[derive(Debug, Clone, Copy)]
pub struct Dictionary<B> {
    src: B,
    strings: Section,
    values: u64,
    nodes: u64,
    count: u32,
    contents: Section,
}

impl<B: Bytes> Dictionary<B> {
    /// `at` is where the list pointer, the count and the tree pointer are.
    pub(crate) fn new(bch: &Bch<B>, at: u64) -> Result<Self> {
        let head: [u8; 12] = bch.src.array_at(at)?;
        let count = le::u32(&head, 4);
        let (mut values, mut nodes) = (0, 0);
        if count != 0 {
            values = inside(&bch.src, bch.contents, le::u32(&head, 0))?;
            nodes = inside(&bch.src, bch.contents, le::u32(&head, 8))?;
            // The list, and a root node and one for each value.
            let fits = |start: u64, size: u64| {
                u64::from(count)
                    .checked_mul(size)
                    .and_then(|n| n.checked_add(start))
                    .and_then(|n| n.checked_add(if size == 12 { 12 } else { 0 }))
                    .is_some_and(|end| end <= bch.src.size())
            };
            if !fits(values, 4) || !fits(nodes, 12) {
                return Err(Error::Invalid("dictionary is larger than the file"));
            }
        }
        Ok(Dictionary {
            src: bch.src.clone(),
            strings: bch.strings,
            contents: bch.contents,
            values,
            nodes,
            count,
        })
    }

    /// The number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count as usize
    }

    /// Whether there are no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// An entry by index, in file order.
    pub fn entry(&self, index: usize) -> Result<Entry<B>> {
        if index >= self.len() {
            return Err(Error::Invalid("no such entry"));
        }
        let object = self.src.u32_at(self.values + 4 * index as u64)?;
        // Node 0 is the root of the tree.
        let name = self.src.u32_at(self.nodes + (index as u64 + 1) * 12 + 8)?;
        Ok(Entry {
            src: self.src.clone(),
            name: inside(&self.src, self.strings, name)?,
            object: inside(&self.src, self.contents, object)?,
        })
    }

    /// All entries.
    pub fn entries(&self) -> impl ExactSizeIterator<Item = Result<Entry<B>>> + '_ {
        (0..self.len()).map(|i| self.entry(i))
    }

    /// Looks an entry up by name: `Ok(None)` if there is none. Reads every name.
    pub fn find(&self, name: &str) -> Result<Option<Entry<B>>> {
        for entry in self.entries() {
            let entry = entry?;
            if entry.name()? == name {
                return Ok(Some(entry));
            }
        }
        Ok(None)
    }

    /// Reads the name of every entry. Names may share one string in the file, so their total is
    /// limited to the size of the file, or a small file could make a large answer.
    fn collect(&self, name: impl Fn(&Entry<B>) -> Result<String>) -> Result<Vec<String>> {
        let mut budget = self.src.size();
        let mut names = Vec::new();
        for entry in self.entries() {
            let name = name(&entry?)?;
            budget = budget
                .checked_sub(name.len() as u64)
                .ok_or(Error::Invalid("names are larger than the file"))?;
            names.push(name);
        }
        Ok(names)
    }

    /// The names of all entries, from the dictionary's tree.
    pub fn names(&self) -> Result<Vec<String>> {
        self.collect(Entry::name)
    }
}

/// One entry: a name and an object.
#[derive(Debug, Clone, Copy)]
pub struct Entry<B> {
    src: B,
    name: u64,
    object: u64,
}

impl<B: Bytes> Entry<B> {
    /// Its name in the dictionary.
    pub fn name(&self) -> Result<String> {
        text(&self.src, self.name)
    }

    /// The object, from its first byte to the end of the file. Its size is not stored.
    pub fn object(&self) -> Result<B> {
        self.src.slice_from(self.object)
    }

    pub(crate) fn object_at(&self) -> u64 {
        self.object
    }
}
