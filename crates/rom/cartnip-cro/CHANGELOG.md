# Changelog

## 0.1.1

Names of modules and symbols are looked for in at most 4096 bytes, and read in steps instead of one byte at a time. It no longer takes time that grows with the square of the file's size to read the names of a damaged file. A name of 4096 bytes or more is `Unsupported`.

## 0.1.0

First version: `Cro` with the header, the segments, exported and imported symbols, and the three tables of
patches, and `CroExt`.
