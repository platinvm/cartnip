# Changelog

## 0.2.0

Exposes `MapEntry` of `cartnip-tiles` 0.2.0. `Probe` follows the one rule of `cartnip-core`: a missing magic number is `No`, a matching one with everything agreeing is `Certain`, and a matching one with something that does not agree is `Likely` (a cut file used to be `No`). The `as_` method comes from `cartnip_core::ext_trait!`; nothing changes for callers.

## 0.1.1

Files whose `NRCS` size is larger than the file are read, as `cartnip-nitro` 0.2.0 cuts the last section to the file; entries that the file does not hold are still an error.

## 0.1.0

First version: `Nscr`, `NscrExt` and `MapEntry` (from `cartnip-tiles`).
