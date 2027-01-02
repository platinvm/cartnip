# Changelog

## 0.1.1

Matrix commands in a shape that would move the geometry (push, pop, store, load, multiply, and a mode other than position) are refused with `Unsupported` instead of being ignored. The memory bound in the documentation is the real one, and a triangle strip that cannot fit the vertex limit is refused before it is built.
Documentation: real files were smoke-tested, read only.

## 0.1.0

First version: `Nsbmd`, `Model`, `Material`, `Matrix` and `Mesh`, which turns a model into triangles.
