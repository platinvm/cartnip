//! Little-endian reads from buffers whose size is already known.
//!
//! These index directly, so they panic if `at` is out of range. Use them on fixed-size arrays
//! read with [`Bytes::array_at`](crate::Bytes::array_at), not on untrusted lengths.

/// Reads a `u16` at `at`.
#[inline]
#[must_use]
pub const fn u16(buf: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([buf[at], buf[at + 1]])
}

/// Reads a `u32` at `at`.
#[inline]
#[must_use]
pub const fn u32(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}

/// Reads a `u64` at `at`.
#[inline]
#[must_use]
pub const fn u64(buf: &[u8], at: usize) -> u64 {
    u32(buf, at) as u64 | (u32(buf, at + 4) as u64) << 32
}

/// Copies `N` bytes starting at `at`.
#[inline]
#[must_use]
pub fn array<const N: usize>(buf: &[u8], at: usize) -> [u8; N] {
    let mut out = [0; N];
    out.copy_from_slice(&buf[at..at + N]);
    out
}
