# Changelog

## 0.2.0

Exposes `Depth` of `cartnip-tiles` 0.2.0. `Probe` follows the one rule of `cartnip-core`: a missing magic number is `No`, a matching one with everything agreeing is `Certain`, and a matching one with something that does not agree is `Likely` (a cut file used to be `No`). The `as_` method comes from `cartnip_core::ext_trait!`; nothing changes for callers.

## 0.1.2

Files whose `TTLP` size is larger than the file are read, as `cartnip-nitro` 0.2.0 cuts the last section to the file; colours that the file does not hold are still an error. `palette` reads the list of palette numbers once instead of one number at a time, which matters for files on disk.

## 0.1.1

With a palette number list (`PMCP`), the colours are that many palettes from the offset on instead of what the size field of the palette section says, cut to the section. The field is wrong in files of the DS tools, as NitroPaint knows and real Pokemon files show; the reasons are in the crate documentation.

## 0.1.0

First version: `Nclr` and `NclrExt`.
