use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
    sync::Arc,
};

use crate::{Result, Source, View};

/// A file read on demand. Nothing is loaded up front.
///
/// The size is measured once, when the source is created.
#[derive(Debug)]
pub struct FileSource {
    file: File,
    size: u64,
    #[cfg(not(any(unix, windows)))]
    cursor: std::sync::Mutex<()>,
}

/// A [`Bytes`](crate::Bytes) handle to (part of) a file.
pub type FileView = View<Arc<FileSource>>;

/// Opens a file as a [`Bytes`](crate::Bytes) handle.
pub fn open_file(path: impl AsRef<Path>) -> Result<FileView> {
    Ok(View::new(Arc::new(FileSource::new(File::open(path)?)?)))
}

impl FileSource {
    /// Wraps an open file.
    pub fn new(file: File) -> Result<Self> {
        let size = file.metadata()?.len();
        Ok(FileSource {
            file,
            size,
            #[cfg(not(any(unix, windows)))]
            cursor: Default::default(),
        })
    }
}

impl Source for FileSource {
    fn size(&self) -> u64 {
        self.size
    }

    #[cfg(unix)]
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        Ok(std::os::unix::fs::FileExt::read_exact_at(
            &self.file, buf, offset,
        )?)
    }

    #[cfg(windows)]
    fn read_at(&self, mut offset: u64, mut buf: &mut [u8]) -> Result<()> {
        while !buf.is_empty() {
            match std::os::windows::fs::FileExt::seek_read(&self.file, buf, offset) {
                Ok(0) => return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into()),
                Ok(n) => {
                    buf = &mut buf[n..];
                    offset += n as u64;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    #[cfg(not(any(unix, windows)))]
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        let _guard = self.cursor.lock().unwrap_or_else(|e| e.into_inner());
        let mut file = &self.file;
        file.seek(SeekFrom::Start(offset))?;
        Ok(file.read_exact(buf)?)
    }
}

/// Adapts a [`Source`] to `std::io::{Read, Seek}` for use with other libraries.
#[derive(Debug, Clone)]
pub struct Reader<S> {
    src: S,
    pos: u64,
}

impl<S: Source> Reader<S> {
    /// Starts reading at the beginning of `src`.
    pub fn new(src: S) -> Self {
        Reader { src, pos: 0 }
    }
}

impl<S: Source> Read for Reader<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.src.size().saturating_sub(self.pos);
        let n = left.min(buf.len() as u64) as usize;
        self.src
            .read_at(self.pos.min(self.src.size()), &mut buf[..n])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl<S: Source> Seek for Reader<S> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(d) => self.src.size().checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        self.pos = target.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Bytes;
    use std::{string::String, vec::Vec};

    #[test]
    fn reader_reads_and_seeks() {
        let mut reader = Reader::new(&b"hello world"[..]);
        let mut text = String::new();
        reader.seek(SeekFrom::End(-5)).unwrap();
        reader.read_to_string(&mut text).unwrap();
        assert_eq!(text, "world");
        reader.seek(SeekFrom::Start(99)).unwrap();
        assert_eq!(reader.read_to_end(&mut Vec::new()).unwrap(), 0);
        assert!(reader.seek(SeekFrom::Current(-100)).is_err());
    }

    #[test]
    fn files_are_sources() {
        let path = std::env::temp_dir().join(std::format!("cartnip-core-{}", std::process::id()));
        std::fs::write(&path, b"abcdef").unwrap();
        let file = open_file(&path).unwrap();
        assert_eq!(&*file.slice(2, 3).unwrap().read_all().unwrap(), b"cde");
        assert!(file.slice(4, 3).is_err());
        std::fs::remove_file(&path).unwrap();
    }
}
