# Changelog

## 0.1.1

`NameList::get` reads at most 4096 bytes instead of everything to the end of the section, so listing the names
of a damaged file, or of any file on disk, no longer takes time that grows with the square of its size. A name
of 4096 bytes or more is `Unsupported`.

## 0.1.0

First version: `Bclyt` with its sections, the layout size, texture and font names, materials (name, colours,
flags, texture maps, texture matrices and coordinate generators), the tree of panes (null, picture, text,
bounding and window) with the fields they share, the fields of pictures and texts, the tree of groups, and
`BclytExt`.
