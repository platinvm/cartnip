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

pub mod be;
mod error;
#[cfg(feature = "std")]
mod io;
pub mod le;
pub mod pcm;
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
///
/// One rule is used by every crate, see [`Probe`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Confidence {
    /// The bytes are not this format.
    No,
    /// Nothing contradicts it, but random data could pass too.
    Maybe,
    /// A magic number matches but something else does not, or the format has no magic number and
    /// everything checked agrees.
    Likely,
    /// A magic number, and everything that can be checked cheaply, agree.
    Certain,
}

impl Confidence {
    /// The answer for a format that starts with a magic number, at `offset`.
    ///
    /// `agrees` is only run if the magic number matches. It should parse the header and check
    /// whatever else is cheap, such as sizes that must fit and checksums.
    pub fn from_magic<B: Bytes>(
        src: &B,
        offset: u64,
        magic: &[u8; 4],
        agrees: impl FnOnce() -> bool,
    ) -> Self {
        if src.expect_magic(offset, magic).is_err() {
            Confidence::No
        } else if agrees() {
            Confidence::Certain
        } else {
            Confidence::Likely
        }
    }

    /// The answer for a format without a magic number: [`Likely`](Confidence::Likely) if `agrees`
    /// (nothing is more than that without one), otherwise [`No`](Confidence::No).
    #[must_use]
    pub fn unmarked(agrees: bool) -> Self {
        if agrees {
            Confidence::Likely
        } else {
            Confidence::No
        }
    }
}

/// Cheap recognition of a format. Separate from [`Format`] because some formats, such as raw
/// tiles, have nothing to recognise.
///
/// # One rule for all crates
///
/// | What the bytes are | Answer |
/// |---|---|
/// | The magic number is missing or different | [`No`](Confidence::No) |
/// | The magic number matches, the header parses and what is cheap to check agrees (see below) | [`Certain`](Confidence::Certain) |
/// | The magic number matches, but the header or something else does not agree | [`Likely`](Confidence::Likely) |
/// | The format has no magic number and everything agrees | [`Likely`](Confidence::Likely), never more |
/// | The format has no magic number and something disagrees | [`No`](Confidence::No) |
///
/// What is cheap to check is the format's own choice, but it is more than the magic number where
/// four bytes are weak evidence: an NCCH is `Certain` only if its extended header, ExeFS or RomFS
/// is there and all of them fit, and an NCSD only if its first partition is an NCCH. Without
/// that they are `Likely`.
///
/// A checksum or fixed value that the format itself defines counts as a magic number: the GBA
/// header (fixed byte and checksum) and the DS header (checksum) are [`Certain`](Confidence::Certain)
/// when it agrees and [`No`](Confidence::No) when it does not, because nothing else in those
/// headers is distinctive enough to say more. [`Maybe`](Confidence::Maybe) is kept for callers who
/// combine answers, and is not returned by these crates.
///
/// Use [`Confidence::from_magic`] and [`Confidence::unmarked`], or the macro [`probe_by_magic!`].
/// Probes read as little as they can and never fail: a source that cannot be read is
/// [`No`](Confidence::No).
pub trait Probe<B: Bytes> {
    /// Looks at as few bytes as possible and says how well they fit.
    fn probe(src: &B) -> Confidence;
}

/// Implements [`Probe`] for a format whose bytes start with a magic number: the magic number
/// must match (`offset` defaults to 0), and [`Format::parse`] must succeed.
///
/// ```
/// use cartnip_core::{probe_by_magic, Bytes, Format, Probe, Confidence, Result, Error};
///
/// struct Tag<B>(B);
/// impl<B: Bytes> Format<B> for Tag<B> {
///     fn parse(src: B) -> Result<Self> { src.expect_magic(0, b"TAG!")?; Ok(Tag(src)) }
/// }
/// probe_by_magic!(Tag, b"TAG!");
///
/// assert_eq!(Tag::probe(&&b"TAG!"[..]), Confidence::Certain);
/// assert_eq!(Tag::probe(&&b"NOPE"[..]), Confidence::No);
/// ```
#[macro_export]
macro_rules! probe_by_magic {
    ($ty:ident, $magic:expr) => {
        $crate::probe_by_magic!($ty, 0, $magic);
    };
    ($ty:ident, $offset:expr, $magic:expr) => {
        impl<B: $crate::Bytes> $crate::Probe<B> for $ty<B> {
            fn probe(src: &B) -> $crate::Confidence {
                $crate::Confidence::from_magic(src, $offset, $magic, || {
                    <$ty<B> as $crate::Format<B>>::parse(src.clone()).is_ok()
                })
            }
        }
    };
}

/// Defines the extension trait of a format: `as_xxx` on any [`Bytes`], which parses them.
///
/// The method starts with `as_` but takes `self`, as the byte types are cheap handles, so the
/// lint about that name is allowed in one place, here.
///
/// ```
/// use cartnip_core::{ext_trait, Bytes, Format, Result};
///
/// struct Tag<B>(B);
/// impl<B: Bytes> Format<B> for Tag<B> {
///     fn parse(src: B) -> Result<Self> { Ok(Tag(src)) }
/// }
/// ext_trait! {
///     /// Adds `as_tag` to any bytes.
///     pub trait TagExt {
///         /// Interprets these bytes as a tag.
///         fn as_tag -> Tag;
///     }
/// }
///
/// let tag = (&b"abc"[..]).as_tag()?;
/// assert_eq!(tag.0, b"abc");
/// # Ok::<(), cartnip_core::Error>(())
/// ```
#[macro_export]
macro_rules! ext_trait {
    (
        $(#[$trait_meta:meta])*
        $vis:vis trait $ext:ident {
            $(#[$method_meta:meta])*
            fn $method:ident -> $ty:ident;
        }
    ) => {
        $(#[$trait_meta])*
        $vis trait $ext: $crate::Bytes {
            $(#[$method_meta])*
            #[allow(clippy::wrong_self_convention)]
            fn $method(self) -> $crate::Result<$ty<Self>> {
                $crate::Bytes::parse_as(self)
            }
        }

        impl<B: $crate::Bytes> $ext for B {}
    };
}

/// The bytes before the first zero, or all of them if there is none.
///
/// Fixed-size text fields of the DS and GBA (titles, game codes, file names) are padded with
/// zeros.
///
/// ```
/// assert_eq!(cartnip_core::trim_zero(b"POKE\0\0\0\0"), b"POKE");
/// assert_eq!(cartnip_core::trim_zero(b"FULL"), b"FULL");
/// ```
#[must_use]
pub fn trim_zero(text: &[u8]) -> &[u8] {
    &text[..text.iter().position(|&b| b == 0).unwrap_or(text.len())]
}

/// The most bytes that [`until_zero`] looks at: a longer text is refused.
pub const MAX_TEXT: u64 = 0x1000;

/// The bytes of `src` before the first zero, or `None` if `src` ends without one.
///
/// Looks at no more than [`MAX_TEXT`] bytes, as many offsets of a damaged file can point into the
/// same long text, and fails with [`Error::Unsupported`] if the zero is not among them. Reads in
/// small steps, so that a name in a file on disk costs one or two reads, and allocates nothing.
///
/// ```
/// use cartnip_core::until_zero;
///
/// assert_eq!(until_zero(&&b"name\0rest"[..])?, Some(&b"name"[..]));
/// assert_eq!(until_zero(&&b"name"[..])?, None);
/// assert!(until_zero(&&[b'a'; 5000][..]).is_err());
/// # Ok::<(), cartnip_core::Error>(())
/// ```
pub fn until_zero<B: Bytes>(src: &B) -> Result<Option<B>> {
    let size = src.size();
    let end = size.min(MAX_TEXT);
    let mut buf = [0; 64];
    let mut at = 0;
    while at < end {
        let step = &mut buf[..(end - at).min(64) as usize];
        src.read_at(at, step)?;
        if let Some(zero) = step.iter().position(|&b| b == 0) {
            return src.slice(0, at + zero as u64).map(Some);
        }
        at += step.len() as u64;
    }
    if size > MAX_TEXT {
        return Err(Error::Unsupported("text is too long"));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_for_probes() {
        let file = &b"MAGIC rest"[..];
        let yes = || true;
        let no = || false;
        assert_eq!(
            Confidence::from_magic(&file, 0, b"MAGI", yes),
            Confidence::Certain
        );
        assert_eq!(
            Confidence::from_magic(&file, 0, b"MAGI", no),
            Confidence::Likely
        );
        assert_eq!(
            Confidence::from_magic(&file, 0, b"NOPE", yes),
            Confidence::No
        );
        // The magic number is not there at all, or the source is too short to hold it.
        assert_eq!(
            Confidence::from_magic(&file, 8, b"MAGI", yes),
            Confidence::No
        );
        assert_eq!(
            Confidence::from_magic(&&b""[..], 0, b"MAGI", yes),
            Confidence::No
        );
        // `agrees` is not run when there is no magic number.
        assert_eq!(
            Confidence::from_magic(&file, 0, b"NOPE", || unreachable!()),
            Confidence::No
        );
        assert_eq!(Confidence::unmarked(true), Confidence::Likely);
        assert_eq!(Confidence::unmarked(false), Confidence::No);
    }

    #[test]
    fn text_up_to_a_zero_is_bounded() {
        // The zero at every place around the steps of 64 bytes and the limit.
        for len in (0..200).chain(4090..4100) {
            let mut data = alloc::vec![b'a'; len];
            let open = if len > 4096 {
                Err(Error::Unsupported("text is too long"))
            } else {
                Ok(None)
            };
            assert_eq!(until_zero(&&data[..]), open, "{len}");
            data.extend(b"\0rest\0");
            let closed = if len > 4095 {
                Err(Error::Unsupported("text is too long"))
            } else {
                Ok(Some(&data[..len]))
            };
            assert_eq!(until_zero(&&data[..]), closed, "{len}");
        }
    }

    #[test]
    fn zero_padded_text_is_trimmed() {
        assert_eq!(trim_zero(b"AB\0\0"), b"AB");
        assert_eq!(trim_zero(b"AB\0CD"), b"AB");
        assert_eq!(trim_zero(b"\0AB"), b"");
        assert_eq!(trim_zero(b""), b"");
    }
}
