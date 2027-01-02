# Changelog

## 0.2.0

`Content` is `#[non_exhaustive]`. The big-endian fields are read with `cartnip_core::be`. `Probe` gives at most `Likely`, as there is no magic number. Error messages no longer name the format (`docs/design.md`). The documentation says what was and was not checked.

## 0.1.0

First version: `Cia`, `Content` and `CiaExt`: the sections, the contents the file includes, and a probe.
