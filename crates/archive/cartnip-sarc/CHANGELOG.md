# Changelog

## 0.1.1

`name` reads the name with one read of at most 4096 bytes instead of one read per byte, which matters for files on disk. The results and errors are the same.

## 0.1.0

First version: `Sarc`, `Node` and `SarcExt`, in both byte orders.
