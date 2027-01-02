# Changelog

## 0.1.1

Has the shape of the other compression crates: `decompress_into` with a limit, `measure` (which decodes through a window of 8 KiB and allocates nothing) and `Info`. A footer with a growth of 0 (not compressed) is documented, and the limit applies to it too. Behaviour change: a block that is not compressed (growth 0) and longer than the limit (256 MiB for `decompress`) is now `Unsupported`, where `decompress` used to return a copy of any size. The error for a truncated block is the one of `cartnip-cx-common`.

## 0.1.0

First version: `decompress` for backwards LZ (DS ARM9 binaries and overlays, 3DS `.code`).
