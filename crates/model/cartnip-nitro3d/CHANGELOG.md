# Changelog

## 0.2.2

`Name::new`, for the lists of names that animation files keep outside dictionaries.

## 0.2.1

`Steps` and `Curve`: how the animation files store a number that changes over time (a value every 1, 2 or 4 frames, then one per frame; a step of 8 is `Unsupported`, any other step or code `Invalid`), shared by the animation crates. The documentation no longer says animation files were not looked at.

## 0.2.0

Breaking: `Nitro3d::open` is `Nitro3d::parse`, with the extension trait `Nitro3dExt::as_nitro3d`. `Block` is `#[non_exhaustive]`. `Name::as_bytes` uses `cartnip_core::trim_zero`. The documentation says what was and was not checked.

## 0.1.0

First version: `Nitro3d`, `Block`, `Dictionary`, `Name`, `fx16` and `fx32`.
