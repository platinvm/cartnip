# Changelog

## 0.2.0

`Encoding` is `#[non_exhaustive]`. Samples are widened with `cartnip_core::pcm`. Error messages no longer name the format (`docs/design.md`).

## 0.1.2

Added `decode_adpcm`, the ADPCM decoder that `Swav::decode` uses, for the blocks of a stream.

## 0.1.1

A SWAV of ADPCM with no room for the decoder state is now an error instead of an empty sample. An unknown encoding is `Error::Invalid`, not `Error::Unsupported`. Documented that a stray PCM16 byte cannot occur.

## 0.1.0

First version: `Swav` with PCM8, PCM16 and IMA ADPCM decoding, and `SwavExt`.
