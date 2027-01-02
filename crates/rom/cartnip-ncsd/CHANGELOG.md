# Changelog

## 0.2.0

Breaking: `partition` with an index of 8 or more is an `Invalid` error, not `Ok(None)`: a list index that is not there is an error everywhere, and a key that is not there is `None`. `Probe` follows the one rule of `cartnip-core`: a missing magic number is `No`, a matching one with everything agreeing is `Certain`, and a matching one with something that does not agree is `Likely` (a cut file used to be `No`). The documentation says what was and was not checked, including the real file.

## 0.1.1

Documentation: `MEDIA_UNIT` is the smallest unit, and the media unit size of the header is applied on top of it.

## 0.1.0

First version: `Ncsd` and `NcsdExt`, with the media id, the eight partitions and a probe.
