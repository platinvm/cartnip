//! Widening of raw PCM samples to 16 bits.

/// Signed 8-bit samples as 16-bit ones: the byte becomes the high half, so the loudness is
/// the same.
///
/// ```
/// let wide: Vec<i16> = cartnip_core::pcm::pcm8_to_i16(&[0x00, 0x7F, 0x80]).collect();
/// assert_eq!(wide, [0, 0x7F00, -0x8000]);
/// ```
pub fn pcm8_to_i16(data: &[u8]) -> impl Iterator<Item = i16> + '_ {
    data.iter().map(|&byte| i16::from(byte as i8) << 8)
}

/// Little-endian 16-bit samples. A last odd byte is ignored.
///
/// ```
/// let samples: Vec<i16> = cartnip_core::pcm::pcm16_le(&[0x01, 0x00, 0xFF, 0xFF, 0x7F]).collect();
/// assert_eq!(samples, [1, -1]);
/// ```
pub fn pcm16_le(data: &[u8]) -> impl Iterator<Item = i16> + '_ {
    data.chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
}
