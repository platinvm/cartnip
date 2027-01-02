//! cartnip for the web page. JavaScript opens a ROM, asks questions about the files in it by path, and
//! gets JSON or bytes back. The ROM is read a piece at a time through a function of the page, so it is
//! never in memory as a whole.
//!
//! A path is the keys that lead to a file, separated by `/`: `12/3` is file 3 of the archive that is file
//! 12. A compressed file is decompressed on the way, so its path is that of what is inside.

mod abi;
mod json;
pub mod tree;
mod view;

use cartnip::core::{Error, Result, Source, View};
use std::{cell::RefCell, rc::Rc};

/// Bytes of the ROM or of something decompressed from it.
pub type Blob = View<Rc<dyn Source>>;

pub fn blob(data: Vec<u8>) -> Blob {
    View::new(Rc::new(data))
}

const BLOCK: u64 = 64 << 10;
const BLOCKS: usize = 64;

/// A file that is read through a function, and keeps the blocks that were read last.
pub struct Cached<F> {
    size: u64,
    read: F,
    blocks: RefCell<Vec<(u64, Vec<u8>)>>,
}

impl<F: Fn(u64, &mut [u8]) -> bool> Cached<F> {
    pub fn new(size: u64, read: F) -> Self {
        let blocks = RefCell::default();
        Cached { size, read, blocks }
    }

    fn fetch(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        if (self.read)(offset, buf) {
            Ok(())
        } else {
            Err(Error::Invalid("the browser could not read the file"))
        }
    }
}

impl<F: Fn(u64, &mut [u8]) -> bool> Source for Cached<F> {
    fn size(&self) -> u64 {
        self.size
    }

    fn read_at(&self, mut offset: u64, mut buf: &mut [u8]) -> Result<()> {
        let len = buf.len() as u64;
        if offset.checked_add(len).is_none_or(|end| end > self.size) {
            let size = self.size;
            return Err(Error::OutOfBounds { offset, len, size });
        }
        if len >= BLOCK {
            return self.fetch(offset, buf);
        }
        while !buf.is_empty() {
            let start = offset / BLOCK * BLOCK;
            let mut blocks = self.blocks.borrow_mut();
            let block = match blocks.iter().position(|(at, _)| *at == start) {
                Some(index) => blocks.remove(index),
                None => {
                    let mut data = vec![0; BLOCK.min(self.size - start) as usize];
                    self.fetch(start, &mut data)?;
                    if blocks.len() == BLOCKS {
                        blocks.remove(0);
                    }
                    (start, data)
                }
            };
            let from = &block.1[(offset - start) as usize..];
            let n = from.len().min(buf.len());
            let (head, tail) = buf.split_at_mut(n);
            head.copy_from_slice(&from[..n]);
            (buf, offset) = (tail, offset + n as u64);
            blocks.push(block);
        }
        Ok(())
    }
}

/// Answers a request: an operation and what it works on, separated by line ends.
pub fn answer(rom: &tree::Rom, request: &str) -> Result<Vec<u8>> {
    let mut words = request.split('\n');
    let operation = words.next().unwrap_or("");
    let path = words.next().unwrap_or("");
    let mut number = || words.next().and_then(|w| w.parse().ok()).unwrap_or(0u64);
    match operation {
        "list" => rom.list(path).map(String::into_bytes),
        "info" => view::info(rom, path).map(String::into_bytes),
        "bytes" => {
            let (offset, len) = (number(), number());
            let file = rom.open(path)?.data;
            let len = len.min(file.size().saturating_sub(offset));
            Ok(file.bytes_at(offset, len)?.into_owned())
        }
        "image" => {
            let index = number() as usize;
            let mut word = || words.next().filter(|w| !w.is_empty());
            let look = view::Look {
                palette: word(),
                tiles: word(),
                sprite: word().map(|w| w == "sprite"),
                bank: word().and_then(|w| w.parse().ok()).unwrap_or(0).min(15),
            };
            view::image(rom, path, index, &look)
        }
        "audio" => view::audio(rom, path, number() as usize),
        "text" => view::messages(rom, path).map(String::into_bytes),
        _ => Err(Error::Invalid("no such request")),
    }
}
