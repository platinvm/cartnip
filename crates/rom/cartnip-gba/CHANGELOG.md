# Changelog

## 0.2.0

Breaking: `MAX_SIZE` is removed, as nothing used it. The title uses `cartnip_core::trim_zero`. Error messages no longer name the format (`docs/design.md`).

## 0.1.1

Documentation: the crate was smoke-tested, read only, on three real GBA dumps.

## 0.1.0

First version: `Gba`, `Header`, `GbaExt`, pointers into the ROM and a search for compressed blocks.
