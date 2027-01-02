# Changelog

## 0.1.1

An unknown depth code in `Depth::from_nitro` is `Error::Invalid`, not `Error::Unsupported`. Fixed the documentation: 8-bit map entries are read by `cartnip-nscr`, as a tile number.

## 0.1.0

First version: `Tiles`, `Depth`, `IndexedImage`, `MapEntry` and `unpack_linear`.
