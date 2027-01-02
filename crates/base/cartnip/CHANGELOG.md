# Changelog

## 0.3.3

Tests on real games, for who has them (`tests/roms`): what `gb`, `gba`, `gba-save`, `nds`, `nitrofs`, `narc`, `sdat`,
`lz10`, `blz`, `ncsd`, `ncch`, `exefs`, `smdh` and `ctr-romfs` find is compared with what ndspy and pyctr find, by
SHA-256. They are skipped where the game is not there. The crate itself does not change.

## 0.3.2

A feature and a module for each of the 37 crates that had none (`aamp`, `bcfnt`, `bch`, `bclan`, `bclim`,
`bclyt`, `bcwav`, `byaml`, `cbmd`, `cgfx`, `cro`, `darc`, `ds-save`, `garc`, `gb`, `gba-save`, `msbp`, `msbt`,
`nanr`, `ncer`, `nftr`, `nsbca`, `nsbma`, `nsbta`, `nsbtp`, `nsbva`, `patch`, `pica200`, `planar`, `sbnk`,
`ssar`, `sseq`, `strm`, `ticket`, `tmd`, `yay0`, `yaz0`), all in `full`. A new test fails when a crate of the
workspace has no feature.

## 0.3.1

Documentation only: the note about missing crates was out of date (`ncer`, `garc`, `darc`, `pica200` and
`bclim` exist); it now says that only some crates have a feature.

## 0.3.0

Breaking, because the crates it re-exports have breaking changes: see their changelogs.

## 0.2.0

Breaking, because `cartnip::nitro` is `cartnip-nitro` 0.2.0: see its changelog.

## 0.1.1

Fixed the documentation of the `std` feature: it is now real, because no format crate turns `std` on
any more. It also turns on the new `std` feature of `cartnip-nds`.

## 0.1.0

First version: the 34 format and support crates, each re-exported behind a feature, and `full`.
