# Changelog

## 0.2.1

`Tiles::at_byte`: the tile that starts at a byte.

## 0.2.0

Breaking: `Tiles::iter` is now `Tiles::decode_all`, because it does not return an iterator but a `Result` of one. `Depth` is `#[non_exhaustive]` and has `colors()`. Pure functions are `#[must_use]`.

## 0.1.1

An unknown depth code in `Depth::from_nitro` is `Error::Invalid`, not `Error::Unsupported`. Fixed the documentation: 8-bit map entries are read by `cartnip-nscr`, as a tile number.

## 0.1.0

First version: `Tiles`, `Depth`, `IndexedImage`, `MapEntry` and `unpack_linear`.
