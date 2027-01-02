# Changelog

## 0.2.1

`name` looks at no more than 4096 bytes. It no longer takes time that grows with the square of the file's size to read the names of a damaged file. A name of 4096 bytes or more is `Unsupported`.

## 0.2.0

`Kind` is `#[non_exhaustive]`. `Probe` follows the one rule of `cartnip-core`: a missing magic number is `No`, a matching one with everything agreeing is `Certain`, and a matching one with something that does not agree is `Likely` (a cut file used to be `No`).

## 0.1.1

Documentation: `name_to_string` replaces bytes that are not UTF-8 with U+FFFD, it does not escape them. Added a test.

## 0.1.0

First version: `Sdat` with `len`, `info`, `name`, `entry` and `file`, `Kind` and `SdatExt`.
