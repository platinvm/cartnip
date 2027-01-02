# Changelog

## 0.1.2

Files whose `TTLP` size is larger than the file are read, as `cartnip-nitro` 0.2.0 cuts the last section to the file; colours that the file does not hold are still an error. `palette` reads the list of palette numbers once instead of one number at a time, which matters for files on disk.

## 0.1.1

With a palette number list (`PMCP`), the colours are that many palettes from the offset on instead of what the size field of the palette section says, cut to the section. The field is wrong in files of the DS tools, as NitroPaint knows and real Pokemon files show; the reasons are in the crate documentation.

## 0.1.0

First version: `Nclr` and `NclrExt`.
