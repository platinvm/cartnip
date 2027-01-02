use alloc::{string::String, vec::Vec};
use cartnip_core::{le, Bytes, Error, Result};

/// The longest name read.
const MAX_NAME: u64 = 0x400;

/// Where a self-relative pointer stored at `at` points, or `None` for a null pointer.
pub(crate) fn pointer<B: Bytes>(src: &B, at: u64) -> Result<Option<u64>> {
    let value = src.u32_at(at)?;
    if value == 0 {
        return Ok(None);
    }
    // Pointers may point backwards.
    at.checked_add_signed(i64::from(value as i32))
        .filter(|&target| target < src.size())
        .map(Some)
        .ok_or(Error::Invalid("pointer"))
}

/// Reads the zero-terminated text at `at`.
pub(crate) fn text<B: Bytes>(src: &B, at: u64) -> Result<String> {
    let size = src.size();
    let window = src.bytes_at(at, MAX_NAME.min(size.saturating_sub(at)))?;
    match window.iter().position(|&byte| byte == 0) {
        Some(len) => Ok(String::from_utf8_lossy(&window[..len]).into_owned()),
        None if window.len() as u64 == MAX_NAME => Err(Error::Invalid("name is too long")),
        None => Err(Error::Invalid("name is not terminated")),
    }
}

/// A dictionary: a tree that maps names to objects. Only the list of entries is used, not the tree.
#[derive(Debug, Clone, Copy)]
pub struct Dictionary<B> {
    src: B,
    nodes: u64,
    count: u32,
}

impl<B: Bytes> Dictionary<B> {
    /// `at` is where the count and the pointer are.
    pub(crate) fn new(src: &B, at: u64) -> Result<Self> {
        let count = src.u32_at(at)?;
        if count == 0 {
            return Ok(Dictionary {
                src: src.clone(),
                nodes: 0,
                count,
            });
        }
        let start = pointer(src, at + 4)?.ok_or(Error::Invalid("dictionary pointer"))?;
        src.expect_magic(start, b"DICT")?;
        let head: [u8; 12] = src.array_at(start)?;
        if le::u32(&head, 8) != count {
            return Err(Error::Invalid("dictionary count"));
        }
        // The root, then one node for each entry.
        let nodes = start + 12;
        let end = u64::from(count)
            .checked_add(1)
            .and_then(|n| n.checked_mul(16))
            .and_then(|n| n.checked_add(nodes))
            .filter(|&end| end <= src.size())
            .ok_or(Error::Invalid("dictionary is larger than the file"))?;
        if u64::from(le::u32(&head, 4)) != end - start {
            return Err(Error::Invalid("dictionary size"));
        }
        Ok(Dictionary {
            src: src.clone(),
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
        // Node 0 is the root of the tree.
        let at = self.nodes + (index as u64 + 1) * 16;
        Ok(Entry {
            src: self.src.clone(),
            name: pointer(&self.src, at + 8)?.ok_or(Error::Invalid("name pointer"))?,
            object: pointer(&self.src, at + 12)?.ok_or(Error::Invalid("object pointer"))?,
        })
    }

    /// All entries. Reads each node as it goes.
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

    /// Reads a name of every entry. Names may share one string in the file, so their total is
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

    /// The names of all entries in the dictionary.
    pub fn names(&self) -> Result<Vec<String>> {
        self.collect(Entry::name)
    }

    /// The names the objects themselves have, see [`Entry::object_name`].
    pub fn object_names(&self) -> Result<Vec<String>> {
        self.collect(Entry::object_name)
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

    /// The name the object itself has. It is usually the same, but a few files name a camera
    /// animation differently in the two places.
    pub fn object_name(&self) -> Result<String> {
        let at = pointer(&self.src, self.object + 0xC)?.ok_or(Error::Invalid("name pointer"))?;
        text(&self.src, at)
    }

    /// The type word at the start of the object: `0x2000_0011` for a texture, for example.
    pub fn object_type(&self) -> Result<u32> {
        self.src.u32_at(self.object)
    }

    /// The object, from its first byte to the end of the file. Its size is not stored.
    pub fn object(&self) -> Result<B> {
        self.src.slice_from(self.object)
    }

    pub(crate) fn source(&self) -> &B {
        &self.src
    }

    pub(crate) fn object_at(&self) -> u64 {
        self.object
    }
}
