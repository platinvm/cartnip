# Changelog

## 0.1.1

`is_code_compressed` returns `Ok(false)` for an NCCH without an extended header (a data archive has no code) instead of an error.
Documentation: `MEDIA_UNIT` is the smallest unit, and the media unit size of the header is applied on top of it.

## 0.1.0

First version: `Ncch` and `NcchExt`, with the header fields, the sections and a probe.
