use alloc::{borrow::Cow, boxed::Box, rc::Rc, sync::Arc, vec, vec::Vec};

use crate::{Error, Format, Result};

/// Random-access bytes.
///
/// Reads take `&self` and an offset instead of moving a shared cursor, so any number of views
/// into one source can be alive at once. The trait is usable as `dyn Source`.
pub trait Source {
    /// Total number of bytes.
    fn size(&self) -> u64;

    /// Fills `buf` with the bytes at `offset`, or fails if they are not all there.
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()>;

    /// The bytes at `offset`: borrowed if they are already in memory, read into a new buffer
    /// if not. The range is checked before anything is allocated.
    fn bytes_at(&self, offset: u64, len: u64) -> Result<Cow<'_, [u8]>> {
        check(offset, len, self.size())?;
        let mut buf = vec![0; to_usize(len)?];
        self.read_at(offset, &mut buf)?;
        Ok(Cow::Owned(buf))
    }
}

pub(crate) fn check(offset: u64, len: u64, size: u64) -> Result<()> {
    match offset.checked_add(len) {
        Some(end) if end <= size => Ok(()),
        _ => Err(Error::OutOfBounds { offset, len, size }),
    }
}

fn to_usize(n: u64) -> Result<usize> {
    usize::try_from(n).map_err(|_| Error::Unsupported("range larger than the address space"))
}

/// A cheap handle to a range of bytes, which can be sliced into smaller handles.
///
/// `clone` and `slice` must not copy the data. Owned buffers such as `Vec<u8>` are not `Bytes`
/// themselves, but method calls on them borrow automatically, so `vec.parse_as::<F>()` works.
pub trait Bytes: Source + Clone {
    /// A handle to `len` bytes at `offset`.
    fn slice(&self, offset: u64, len: u64) -> Result<Self>;

    /// A handle to everything from `offset` on.
    fn slice_from(&self, offset: u64) -> Result<Self> {
        let size = self.size();
        check(offset, 0, size)?;
        self.slice(offset, size - offset)
    }

    /// All the bytes: borrowed if in memory, otherwise read.
    fn read_all(&self) -> Result<Cow<'_, [u8]>> {
        self.bytes_at(0, self.size())
    }

    /// Copies a fixed number of bytes, typically a header.
    #[inline]
    fn array_at<const N: usize>(&self, offset: u64) -> Result<[u8; N]> {
        let mut buf = [0; N];
        self.read_at(offset, &mut buf)?;
        Ok(buf)
    }

    /// Reads one byte.
    #[inline]
    fn u8_at(&self, offset: u64) -> Result<u8> {
        Ok(self.array_at::<1>(offset)?[0])
    }

    /// Reads a little-endian `u16`.
    #[inline]
    fn u16_at(&self, offset: u64) -> Result<u16> {
        self.array_at(offset).map(u16::from_le_bytes)
    }

    /// Reads a little-endian `u32`.
    #[inline]
    fn u32_at(&self, offset: u64) -> Result<u32> {
        self.array_at(offset).map(u32::from_le_bytes)
    }

    /// Reads a little-endian `u64`.
    #[inline]
    fn u64_at(&self, offset: u64) -> Result<u64> {
        self.array_at(offset).map(u64::from_le_bytes)
    }

    /// Reads a big-endian `u16`.
    #[inline]
    fn u16_be_at(&self, offset: u64) -> Result<u16> {
        self.array_at(offset).map(u16::from_be_bytes)
    }

    /// Reads a big-endian `u32`.
    #[inline]
    fn u32_be_at(&self, offset: u64) -> Result<u32> {
        self.array_at(offset).map(u32::from_be_bytes)
    }

    /// Reads a big-endian `u64`.
    #[inline]
    fn u64_be_at(&self, offset: u64) -> Result<u64> {
        self.array_at(offset).map(u64::from_be_bytes)
    }

    /// Fails unless the four bytes at `offset` are `expected`.
    fn expect_magic(&self, offset: u64, expected: &[u8; 4]) -> Result<()> {
        let found = self.array_at(offset)?;
        if &found == expected {
            Ok(())
        } else {
            Err(Error::BadMagic {
                expected: *expected,
                found,
            })
        }
    }

    /// Interprets these bytes as `F`.
    fn parse_as<F: Format<Self>>(self) -> Result<F> {
        F::parse(self)
    }
}

impl Source for [u8] {
    #[inline]
    fn size(&self) -> u64 {
        self.len() as u64
    }

    #[inline]
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        buf.copy_from_slice(sub(self, offset, buf.len() as u64)?);
        Ok(())
    }

    #[inline]
    fn bytes_at(&self, offset: u64, len: u64) -> Result<Cow<'_, [u8]>> {
        sub(self, offset, len).map(Cow::Borrowed)
    }
}

#[inline]
fn sub(data: &[u8], offset: u64, len: u64) -> Result<&[u8]> {
    check(offset, len, data.len() as u64)?;
    // Both fit in usize: they are at most data.len().
    Ok(&data[offset as usize..(offset + len) as usize])
}

impl<'a> Bytes for &'a [u8] {
    #[inline]
    fn slice(&self, offset: u64, len: u64) -> Result<&'a [u8]> {
        sub(self, offset, len)
    }
}

macro_rules! delegate {
    ($([$($generics:tt)*] $ty:ty),* $(,)?) => {$(
        impl<$($generics)*> Source for $ty {
            #[inline]
            fn size(&self) -> u64 {
                (**self).size()
            }
            #[inline]
            fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
                (**self).read_at(offset, buf)
            }
            #[inline]
            fn bytes_at(&self, offset: u64, len: u64) -> Result<Cow<'_, [u8]>> {
                (**self).bytes_at(offset, len)
            }
        }
    )*};
}

delegate! {
    [S: Source + ?Sized] &S ,
    [S: Source + ?Sized] Box<S> ,
    [S: Source + ?Sized] Rc<S> ,
    [S: Source + ?Sized] Arc<S> ,
    [] Vec<u8> ,
}

/// A range of any cloneable [`Source`], such as `&S`, `Rc<S>` or `Arc<S>`.
///
/// Slicing a view narrows the range rather than wrapping the view in another one, so deeply
/// nested data costs no more to read than the top level.
#[derive(Debug, Clone, Copy)]
pub struct View<S> {
    src: S,
    start: u64,
    len: u64,
}

impl<S: Source> View<S> {
    /// A view of the whole source.
    pub fn new(src: S) -> Self {
        let len = src.size();
        View { src, start: 0, len }
    }

    /// Where this view starts in the underlying source.
    pub fn offset(&self) -> u64 {
        self.start
    }
}

impl<S: Source> Source for View<S> {
    #[inline]
    fn size(&self) -> u64 {
        self.len
    }

    #[inline]
    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        check(offset, buf.len() as u64, self.len)?;
        self.src.read_at(self.start + offset, buf)
    }

    #[inline]
    fn bytes_at(&self, offset: u64, len: u64) -> Result<Cow<'_, [u8]>> {
        check(offset, len, self.len)?;
        self.src.bytes_at(self.start + offset, len)
    }
}

impl<S: Source + Clone> Bytes for View<S> {
    fn slice(&self, offset: u64, len: u64) -> Result<Self> {
        check(offset, len, self.len)?;
        Ok(View {
            src: self.src.clone(),
            start: self.start + offset,
            len,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_point_into_the_original() {
        let data = [1u8, 2, 3, 4, 5];
        let inner = (&data[..]).slice(1, 3).unwrap().slice(1, 2).unwrap();
        assert_eq!(inner, [3, 4]);
        assert_eq!(inner.as_ptr(), data[2..].as_ptr());
    }

    #[test]
    fn both_byte_orders() {
        let data = &[1u8, 2, 3, 4, 5, 6, 7, 8][..];
        assert_eq!(
            (data.u16_at(0), data.u16_be_at(0)),
            (Ok(0x0201), Ok(0x0102))
        );
        assert_eq!(
            (data.u32_at(4), data.u32_be_at(4)),
            (Ok(0x0807_0605), Ok(0x0506_0708))
        );
        assert_eq!(data.u64_at(0).map(u64::swap_bytes), data.u64_be_at(0));
        assert!(data.u64_be_at(1).is_err());
    }

    #[test]
    fn views_flatten_and_stay_in_bounds() {
        let data: Arc<[u8]> = Arc::from([1u8, 2, 3, 4, 5]);
        let inner = View::new(data).slice(1, 3).unwrap().slice(1, 2).unwrap();
        assert_eq!(inner.offset(), 2);
        assert!(matches!(inner.read_all().unwrap(), Cow::Borrowed([3, 4])));
        // Byte 5 exists in the source, but not in this view.
        assert!(inner.u8_at(2).is_err());
        assert!(inner.slice(1, 2).is_err());
        assert!(inner.slice(u64::MAX, 2).is_err());
    }

    #[test]
    fn dyn_sources_work() {
        let boxed: Box<dyn Source> = Box::new(vec![1u8, 2, 3]);
        let view = View::new(&*boxed);
        assert_eq!(view.slice_from(1).unwrap().u16_at(0).unwrap(), 0x0302);
    }

    /// Claims to be huge; reading past the real data fails.
    struct Liar;
    impl Source for Liar {
        fn size(&self) -> u64 {
            4
        }
        fn read_at(&self, _: u64, _: &mut [u8]) -> Result<()> {
            Ok(())
        }
    }

    #[test]
    fn length_is_checked_before_allocating() {
        assert!(Liar.bytes_at(0, u64::MAX).is_err());
        assert!(Liar.bytes_at(0, 1 << 40).is_err());
    }
}
