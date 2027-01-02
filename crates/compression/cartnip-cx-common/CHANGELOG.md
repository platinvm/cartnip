# Changelog

## 0.2.0

`Scheme` is `#[non_exhaustive]`, so decoders need a `_` arm.

## 0.1.1

Documentation: what a size of 0 in a header means for each scheme and what it was compared with, the meaning of the return value of `header`, and the real rule for how much memory is reserved up front. A test in `cartnip-cx` pins the behaviour.

## 0.1.0

First version: the 4-byte header, `Scheme`, `Info`, the `Sink` and `Decoder` traits, the shared LZ
loop, and the `codec_api!` macro that the compression crates use.
