# Changelog

## 0.2.0

`Probe` follows the one rule of `cartnip-core`: a missing magic number is `No`, a matching one with everything agreeing is `Certain`, and a matching one with something that does not agree is `Likely` (a cut file used to be `No`). The `as_` method comes from `cartnip_core::ext_trait!`; nothing changes for callers.

## 0.1.1

An archive cut inside one of its sections is an error, as before `cartnip-nitro` 0.2.0: the three sections are read with `require_whole`, so `Probe` does not say `Certain` for it either.

## 0.1.0

First version: `Narc` and `NarcExt`, with the name table types of `cartnip-nitrofs`.
