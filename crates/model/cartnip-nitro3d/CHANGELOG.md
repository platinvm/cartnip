# Changelog

## 0.2.0

Breaking: `Nitro3d::open` is `Nitro3d::parse`, with the extension trait `Nitro3dExt::as_nitro3d`. `Block` is `#[non_exhaustive]`. `Name::as_bytes` uses `cartnip_core::trim_zero`. The documentation says what was and was not checked.

## 0.1.0

First version: `Nitro3d`, `Block`, `Dictionary`, `Name`, `fx16` and `fx32`.
