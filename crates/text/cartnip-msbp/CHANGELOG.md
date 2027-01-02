# Changelog

## 0.1.1

Added `IntType` and `Kind::int_type`: a typed view of the integer types 0 to 5 with the numbering of PylibMS and of the decompiled library (0 to 2 unsigned 8, 16, 32 bits; 3 to 5 signed). This is the better supported reading, at about 80% confidence, and **not confirmed by a raw real file**; the signedness of 3 to 5 has no check against real data. Jungle 0.0.14 and the documentation of the format number them differently (signed 8, unsigned 8, signed 16, unsigned 16, signed 32, unsigned 32), and `IntType::from_jungle_code` reads that numbering. `Kind::Integer(u8)` still gives the raw number, unchanged.

## 0.1.0

First version: `Msbp`, with its colors, attributes, tag groups, tags, tag parameters, styles, source files and fonts, for versions 3 and 4, in both byte orders and all three encodings.
