# Changelog

## 0.1.1

`name` looks at no more than 4096 bytes, and reads in steps instead of one byte at a time. It no longer takes time that grows with the square of the file's size to read the names of a damaged file. A name of 4096 bytes or more is `Unsupported`.

## 0.1.0

First version: `Nanr` with the animations (element kind, play mode, loop start, name) and their frames (cell,
duration, and the translation, rotation and scale of the kinds that have them), and `NanrExt`.
