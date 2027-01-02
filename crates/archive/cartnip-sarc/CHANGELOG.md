# Changelog

## 0.2.1

Documentation: oead, which the results are compared with, is a community library, not Nintendo's own code.

## 0.2.0

`Node` is `#[non_exhaustive]`. `Probe` follows the one rule of `cartnip-core`: a missing magic number is `No`, a matching one with everything agreeing is `Certain`, and a matching one with something that does not agree is `Likely` (a cut file used to be `No`). Error messages no longer name the format (`docs/design.md`). The documentation says what was and was not checked.

## 0.1.1

`name` reads the name with one read of at most 4096 bytes instead of one read per byte, which matters for files on disk. The results and errors are the same.

## 0.1.0

First version: `Sarc`, `Node` and `SarcExt`, in both byte orders.
