use alloc::{string::String, vec, vec::Vec};
use cartnip_core::{le, Bytes, Error, Result};
use core::fmt;

const ROOT: u16 = 0xF000;

/// Most path text a listing will produce. Names can be shared by many entries, so a small
/// damaged file could otherwise expand to gigabytes.
const MAX_PATH_TEXT: usize = 64 << 20;

/// A directory tree that gives names to file ids.
#[derive(Debug, Clone, Copy)]
pub struct NameTable<B> {
    src: B,
    dirs: u16,
}

/// A file or directory name, up to 127 bytes. Usually ASCII, sometimes Shift JIS.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Name {
    len: u8,
    buf: [u8; 127],
}

impl Name {
    /// The name as stored.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..usize::from(self.len)]
    }

    /// The name as text, if it is valid UTF-8.
    #[must_use]
    pub fn to_str(&self) -> Option<&str> {
        core::str::from_utf8(self.as_bytes()).ok()
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"{}\"", self.as_bytes().escape_ascii())
    }
}

/// What a name refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Target {
    /// A file, by its index in the file table.
    File(u16),
    /// A directory, for [`NameTable::entries`].
    Dir(u16),
}

/// A named item in a directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Entry {
    /// Its name within the directory.
    pub name: Name,
    /// What it refers to.
    pub target: Target,
}

impl<B: Bytes> NameTable<B> {
    /// The root directory's id.
    pub const ROOT: u16 = ROOT;

    /// Reads the table's header.
    pub fn new(src: B) -> Result<Self> {
        // The root has no parent, so that field holds the number of directories.
        let dirs = src.u16_at(6)?;
        if dirs > 0x1000 {
            return Err(Error::Invalid("too many directories"));
        }
        Ok(NameTable { src, dirs })
    }

    /// Lists a directory. Stops after the first damaged entry.
    pub fn entries(&self, dir: u16) -> Result<impl Iterator<Item = Result<Entry>> + '_> {
        let index = dir.checked_sub(ROOT).filter(|&i| i < self.dirs);
        let index = index.ok_or(Error::Invalid("no such directory"))?;
        let head: [u8; 8] = self.src.array_at(u64::from(index) * 8)?;
        let mut pos = u64::from(le::u32(&head, 0));
        let mut file = le::u16(&head, 4);
        let mut done = false;
        Ok(core::iter::from_fn(move || {
            if done {
                return None;
            }
            let entry = self.entry_at(&mut pos, &mut file).transpose();
            done = !matches!(entry, Some(Ok(_)));
            entry
        }))
    }

    fn entry_at(&self, pos: &mut u64, file: &mut u16) -> Result<Option<Entry>> {
        let tag = self.src.u8_at(*pos)?;
        let len = tag & 0x7F;
        if len == 0 {
            return if tag == 0 {
                Ok(None)
            } else {
                Err(Error::Invalid("empty directory name"))
            };
        }
        let mut name = Name { len, buf: [0; 127] };
        self.src
            .read_at(*pos + 1, &mut name.buf[..usize::from(len)])?;
        *pos += 1 + u64::from(len);
        let target = if tag & 0x80 != 0 {
            *pos += 2;
            Target::Dir(self.src.u16_at(*pos - 2)?)
        } else {
            let id = *file;
            *file = file.wrapping_add(1);
            Target::File(id)
        };
        Ok(Some(Entry { name, target }))
    }

    /// Looks up a path such as `"a/0/1/2"`. Case matters; a leading `/` is allowed.
    pub fn find(&self, path: &str) -> Result<Option<Target>> {
        let mut target = Target::Dir(ROOT);
        for part in path.split('/').filter(|part| !part.is_empty()) {
            let Target::Dir(dir) = target else {
                return Ok(None);
            };
            let mut found = None;
            for entry in self.entries(dir)? {
                let entry = entry?;
                if entry.name.as_bytes() == part.as_bytes() {
                    found = Some(entry.target);
                    break;
                }
            }
            match found {
                Some(next) => target = next,
                None => return Ok(None),
            }
        }
        Ok(Some(target))
    }

    /// Every named file with its full path. Names that are not UTF-8 are escaped.
    pub fn files(&self) -> Result<Vec<(String, u16)>> {
        let mut seen = vec![false; usize::from(self.dirs)];
        let mut pending = vec![(ROOT, String::new())];
        let mut files = Vec::new();
        let mut text = 0;
        while let Some((dir, prefix)) = pending.pop() {
            // Each directory is listed once, so a damaged table cannot loop forever.
            match seen.get_mut(usize::from(dir.wrapping_sub(ROOT))) {
                Some(seen) if !*seen => *seen = true,
                _ => return Err(Error::Invalid("directory tree")),
            }
            for entry in self.entries(dir)? {
                let entry = entry?;
                let path = match entry.name.to_str() {
                    Some(name) => alloc::format!("{prefix}{name}"),
                    None => alloc::format!("{prefix}{}", entry.name.as_bytes().escape_ascii()),
                };
                text += path.len();
                if text > MAX_PATH_TEXT {
                    return Err(Error::Invalid("directory tree"));
                }
                match entry.target {
                    Target::File(_) if files.len() == 0x1_0000 => {
                        return Err(Error::Invalid("more names than file ids"))
                    }
                    Target::File(id) => files.push((path, id)),
                    Target::Dir(_) if pending.len() >= usize::from(self.dirs) => {
                        return Err(Error::Invalid("directory tree"))
                    }
                    Target::Dir(id) => pending.push((id, path + "/")),
                }
            }
        }
        files.sort_by_key(|&(_, id)| id);
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `a.bin` (5) and `d/` holding `b` (6).
    fn table() -> Vec<u8> {
        let mut t = vec![16, 0, 0, 0, 5, 0, 2, 0, 27, 0, 0, 0, 6, 0, 0, 0xF0];
        t.extend(b"\x05a.bin\x81d\x01\xF0\x00\x01b\x00");
        t
    }

    #[test]
    fn lookup_and_listing() {
        let data = table();
        let names = NameTable::new(&data[..]).unwrap();
        assert_eq!(names.find("/d/b").unwrap(), Some(Target::File(6)));
        assert_eq!(names.find("d").unwrap(), Some(Target::Dir(0xF001)));
        assert_eq!(names.find("a.bin/x").unwrap(), None);
        assert_eq!(
            names.files().unwrap(),
            [("a.bin".into(), 5), ("d/b".into(), 6)]
        );
    }

    #[test]
    fn cycles_are_reported() {
        let mut data = table();
        data[24] = 0x00; // `d` now points at the root
        assert!(NameTable::new(&data[..]).unwrap().files().is_err());
    }
}
