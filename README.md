<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/logo-dark.svg">
  <img src="brand/logo.svg" alt="cartnip" width="420">
</picture>

Rust crates for the file formats of Nintendo consoles.

## Goals

- **One small crate per format**, named after it. Use only the ones you need.
- **Read from anywhere:** memory, a file, or storage of your own, without loading it whole.
- **Safe on damaged files.** They give an error, not a panic or runaway memory use.
- **Easy to embed:** `no_std` + `alloc`, no `unsafe`, and no dependencies outside this workspace.
- **In the long run, every Nintendo console** from the NES to the Switch. See the
  [roadmap](ROADMAP.md).

Not goals:

- **Decryption.** It needs keys that cannot be distributed. Bring decrypted data.
- **Writing files**, at least until reading them is settled.
- **Emulation, or converting to other formats.** These crates are meant as a base for such tools.

To look inside a ROM without writing code, there is a web page in [`web/`](web/README.md).

What exists, how well each format was checked and what is missing is in the [roadmap](ROADMAP.md).
See also the [design ideas](docs/design.md) and [how work gets in](CONTRIBUTING.md).

Not affiliated with or endorsed by Nintendo. No game data, keys or Nintendo code will be included.

## Licence

MIT or Apache-2.0, at your option.
