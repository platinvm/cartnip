//! Big-endian reads from buffers whose size is already known.
//!
//! The same rules as [`le`](crate::le): these index directly, so they panic if `at` is out of
//! range. Use them on fixed-size arrays read with [`Bytes::array_at`](crate::Bytes::array_at).

/// Reads a `u16` at `at`.
#[inline]
#[must_use]
pub const fn u16(buf: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([buf[at], buf[at + 1]])
}

/// Reads a `u32` at `at`.
#[inline]
#[must_use]
pub const fn u32(buf: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}

/// Reads a `u64` at `at`.
#[inline]
#[must_use]
pub const fn u64(buf: &[u8], at: usize) -> u64 {
    (u32(buf, at) as u64) << 32 | u32(buf, at + 4) as u64
}

/// Copies `N` bytes starting at `at`. The same as [`le::array`](crate::le::array): a copy has no
/// byte order, and this name is for code that is reading big-endian fields.
#[inline]
#[must_use]
pub fn array<const N: usize>(buf: &[u8], at: usize) -> [u8; N] {
    crate::le::array(buf, at)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_most_significant_first() {
        let buf = [1, 2, 3, 4, 5, 6, 7, 8];
        assert_eq!(super::u16(&buf, 1), 0x0203);
        assert_eq!(super::u32(&buf, 2), 0x0304_0506);
        assert_eq!(super::u64(&buf, 0), 0x0102_0304_0506_0708);
        assert_eq!(super::array::<3>(&buf, 5), [6, 7, 8]);
    }
}
