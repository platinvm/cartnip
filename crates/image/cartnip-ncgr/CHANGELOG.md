# Changelog

## 0.2.1

`Ncgr::tile_data`: the pixels as tiles also if they are stored as one picture, for drawing sprites.

## 0.2.0

Exposes `Depth` and `Tiles` of `cartnip-tiles` 0.2.0. `Probe` follows the one rule of `cartnip-core`: a missing magic number is `No`, a matching one with everything agreeing is `Certain`, and a matching one with something that does not agree is `Likely` (a cut file used to be `No`). The `as_` method comes from `cartnip_core::ext_trait!`; nothing changes for callers.

## 0.1.2

The 3,341 NCGRs of Pokemon Black whose `RAHC` size is larger than the file are read, as `cartnip-nitro` 0.2.0 cuts the last section to the file. Pixels that the file does not hold are still an error.

## 0.1.1

If the declared size of the pixel data is larger than the `RAHC` section but the file holds all of it, the whole of it is read instead of being cut at the end of the section. Two real Pokemon files lost their last tile that way. The reasons are in the crate documentation.

## 0.1.0

First version: `Ncgr` and `NcgrExt`.
