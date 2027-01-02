# Changelog

## 0.1.1

A SWAV of ADPCM with no room for the decoder state is now an error instead of an empty sample. An unknown encoding is `Error::Invalid`, not `Error::Unsupported`. Documented that a stray PCM16 byte cannot occur.

## 0.1.0

First version: `Swav` with PCM8, PCM16 and IMA ADPCM decoding, and `SwavExt`.
