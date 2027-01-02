# Changelog

## 0.3.0

`Cell::to_image` draws a cell with the tiles of an NCGR. `Object::priority`.

## 0.2.0

`Cell` is `#[non_exhaustive]`. `Probe` follows the one rule of `cartnip-core`. The `as_` method comes from `cartnip_core::ext_trait!`. Pure functions are `#[must_use]`. It calls `NitroFile::parse`, and reads a last `KBEC` section that is longer than the file as `cartnip-nitro` 0.3.0 does.

## 0.1.1

A file cut inside the `KBEC` section is an error, as before `cartnip-nitro` 0.2.0: the section is read with `require_whole`.

## 0.1.0

First version: `Ncer` and `NcerExt`.
