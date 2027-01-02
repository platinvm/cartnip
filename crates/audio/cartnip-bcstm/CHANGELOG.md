# Changelog

## 0.2.1

`Adpcm` and `Context` are defined in `cartnip-dsp-adpcm` and re-exported; the paths and fields stay the same.

## 0.2.0

`Encoding` is `#[non_exhaustive]`. A big-endian file is `Unsupported`, any other byte order mark is `Invalid`. `Probe` follows the one rule of `cartnip-core`: a missing magic number is `No`, a matching one with everything agreeing is `Certain`, and a matching one with something that does not agree is `Likely` (a cut file used to be `No`). Error messages no longer name the format (`docs/design.md`).

## 0.1.1

An unknown encoding is `Error::Invalid`, not `Error::Unsupported`.

## 0.1.0

First version: `Bcstm` with PCM8, PCM16 and DSP-ADPCM decoding, and `BcstmExt`.
