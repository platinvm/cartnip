# Changelog

## 0.2.1

New: `until_zero`, which finds the end of a text that ends at a zero, and its limit `MAX_TEXT`.

## 0.2.0

New: `Confidence::from_magic` and `unmarked`, the macros `probe_by_magic!` and `ext_trait!`, `trim_zero`, `be` (big-endian reads, like `le`), and `pcm` (8 and 16-bit samples widened). `Confidence` is `#[non_exhaustive]` and its documentation now says what each answer means for every crate. Pure functions are `#[must_use]`.

## 0.1.0

First version: `Source`, `Bytes`, `View`, `Format`, `Probe`, `Error`, little-endian helpers and,
with the `std` feature, file access and `std::io` adapters.
