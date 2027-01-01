//! The byte layer every format crate here is built on.
//!
//! * [`Source`]: anything that can be read at an offset. Implement this for your own storage.
//! * [`Bytes`]: a cheap handle to a range of bytes that can be sliced again and again.
//!   `&[u8]` is one; [`View`] turns any cloneable `Source` into one.
//! * [`Format`]: an interpretation of some bytes.
//! * [`Probe`]: optionally, a guess at whether some bytes look like that format.
//!
//! Slicing a `Bytes` gives back the *same type*. A file inside an archive inside a ROM held in
//! memory is therefore a plain `&[u8]` into the original buffer, however deep it was nested.
//!
//! ```
//! use cartnip_core::{Bytes, Error, Format};
//!
//! struct Pair<B> { left: B, right: B }
//!
//! impl<B: Bytes> Format<B> for Pair<B> {
//!     fn parse(src: B) -> Result<Self, Error> {
//!         let split = u64::from(src.u8_at(0)?);
//!         Ok(Pair { left: src.slice(1, split)?, right: src.slice_from(1 + split)? })
//!     }
//! }
//!
//! let data = vec![2, b'h', b'i', b'!'];
//! let pair = data.parse_as::<Pair<_>>()?;
//! assert_eq!(pair.left, b"hi"); // borrowed from `data`, nothing was copied
//! assert_eq!(pair.right, b"!");
//! # Ok::<(), Error>(())
//! ```
//! # What was checked, and what was not
//!
//! Reads, slices, views, files and the `std::io` reader were compared with slice indexing,
//! `from_le_bytes` and `std::io::Cursor` over every range near the edges, including `u64::MAX`.
//! Ranges are refused before anything is allocated or read.
//!
//! Not checked: the Windows and non-Unix file paths (only Linux was run), files that are changed
//! by another program while open (they give errors, but the size is not measured again), and
//! any real game file. A [`Source`] that reports a size it cannot deliver is the implementor's
//! fault: `read_all` allocates as much as the source claims to have.
#![no_std]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

mod error;
#[cfg(feature = "std")]
mod io;
pub mod le;
mod source;

pub use error::{Error, Result};
#[cfg(feature = "std")]
pub use io::{open_file, FileSource, FileView, Reader};
pub use source::{Bytes, Source, View};

/// An interpretation of some bytes.
///
/// Implementations should be lazy: validate the header, remember offsets, and leave payloads
/// unread until they are asked for. They must return an error, never panic, on malformed input.
pub trait Format<B: Bytes>: Sized {
    /// Interprets `src` as this format.
    fn parse(src: B) -> Result<Self>;
}

/// How strongly some bytes resemble a format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Confidence {
    /// The bytes are not this format.
    No,
    /// Nothing contradicts it, but random data could pass too.
    Maybe,
    /// A magic number or several consistent fields match.
    Likely,
    /// A magic number and a checksum or size agree.
    Certain,
}

/// Cheap recognition of a format. Separate from [`Format`] because some formats, such as raw
/// tiles, have nothing to recognise.
pub trait Probe<B: Bytes> {
    /// Looks at as few bytes as possible and says how well they fit.
    fn probe(src: &B) -> Confidence;
}
