# Changelog

## 0.2.0

`Node`, `Shape`, `Material`, `Mesh`, `Group` and `Vertex` are `#[non_exhaustive]`. `Probe` follows the one rule of `cartnip-core`: a missing magic number is `No`, a matching one with everything agreeing is `Certain`, and a matching one with something that does not agree is `Likely` (a cut file used to be `No`). Error messages no longer name the format (`docs/design.md`).

## 0.1.1

Matrix commands in a shape that would move the geometry (push, pop, store, load, multiply, and a mode other than position) are refused with `Unsupported` instead of being ignored. The memory bound in the documentation is the real one, and a triangle strip that cannot fit the vertex limit is refused before it is built.
Documentation: real files were smoke-tested, read only.

## 0.1.0

First version: `Nsbmd`, `Model`, `Material`, `Matrix` and `Mesh`, which turns a model into triangles.
