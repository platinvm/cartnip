# Changelog

## 0.2.0

`TextureFormat` is `#[non_exhaustive]`. A texture without a format is `Invalid`, not `Unsupported`. `Probe` follows the one rule of `cartnip-core`: a missing magic number is `No`, a matching one with everything agreeing is `Certain`, and a matching one with something that does not agree is `Likely` (a cut file used to be `No`). Error messages no longer name the format (`docs/design.md`).

## 0.1.0

First version: `Nsbtx`, `Tex0`, `Texture`, `Palette` and `TextureFormat`, with decoding to RGBA.
