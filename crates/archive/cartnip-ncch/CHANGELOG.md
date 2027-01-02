# Changelog

## 0.2.0

`Probe` follows the one rule of `cartnip-core`: a missing magic number is `No`, a matching one with everything agreeing is `Certain`, and a matching one with something that does not agree is `Likely` (a cut file used to be `No`). The product code uses `cartnip_core::trim_zero`. The documentation says what was and was not checked, including the real file. Error messages no longer name the format (`docs/design.md`).

## 0.1.1

`is_code_compressed` returns `Ok(false)` for an NCCH without an extended header (a data archive has no code) instead of an error.
Documentation: `MEDIA_UNIT` is the smallest unit, and the media unit size of the header is applied on top of it.

## 0.1.0

First version: `Ncch` and `NcchExt`, with the header fields, the sections and a probe.
