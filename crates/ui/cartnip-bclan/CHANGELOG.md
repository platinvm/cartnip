# Changelog

## 0.1.1

Names are looked for in at most 4096 bytes, and read in steps instead of one byte at a time. It no longer takes time that grows with the square of the file's size to read the names of a damaged file. A name of 4096 bytes or more is `Unsupported`, and a file that cannot be read gives that error instead of "name has no end".

## 0.1.0

First version: `Bclan` with its sections, the animation tag (`pat1`: name, frame range, groups) and the animation
information (`pai1`: texture names, and per pane or material the tags, curves and key frames), and `BclanExt`.
