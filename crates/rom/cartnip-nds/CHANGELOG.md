# Changelog

## 0.2.0

`Language` of the banner is documented and `#[non_exhaustive]`, as are `Cpu` and `Overlay`. An unknown banner version is `Invalid`, not `Unsupported`. The title uses `cartnip_core::trim_zero`. Error messages no longer name the format (`docs/design.md`).

## 0.1.1

New `std` feature, which turns on that of `cartnip-core` (`open_file` and the `std::io` adapters used by the documentation example). The `cartnip` crate's `std` turns it on.

## 0.1.0

First version: `Nds` and `NdsExt`, `Header`, `Overlay`, `Banner`, `Language`, `Cpu` and `crc16`, with the name table types of `cartnip-nitrofs`.
