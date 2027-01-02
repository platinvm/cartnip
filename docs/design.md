# Design ideas

Where the code should go, and why. These are the rules the crates on `main` follow, and what is
still only an intention is said so. This page changes when the code does.

- **One crate per format.** A tool that needs one format should not have to build forty.
- **Slicing bytes gives back the same type.** A file in an archive in a ROM in memory should still be
  a `&[u8]` into the original buffer, and the same code should read from disk.
- **Parsing is lazy.** ROMs are large. Read the header, remember offsets, and leave the contents until
  they are asked for.
- **Containers do not guess.** An archive returns bytes and leaves their meaning to the caller.
  Otherwise every archive crate would depend on every format crate.
- **Offsets, sizes and counts are never trusted.** Check them against the file before using them, and
  check limits before allocating rather than after. People will open files they did not make.
- **No `unsafe`, no outside dependencies, and `no_std` with `alloc`.** This keeps the crates easy to
  audit and to embed. The workspace denies `unsafe_code`; only a few test files allow it, to count
  allocations. File access and `std::io` adapters are behind the `std` feature of `cartnip-core`
  (and `cartnip-nds`), on by default and off with `default-features = false`.

## Errors

The same kind and the same kind of text in every crate.

- **`BadMagic`**: the signature is not the one the format starts with. **`OutOfBounds`**: something
  reads or slices past the end of the data.
- **`Invalid`**: the data contradicts the format or itself, and that includes a value that the format
  does not define, such as an unknown encoding, depth or version code.
- **`Unsupported`**: the data may be fine, but this crate does not do it, or refuses it on purpose
  because of a limit: big-endian files, IMA ADPCM, matrix commands, a decompressed size over the limit.
  It is not for an unknown code.
- **Messages** say what is wrong, start in lower case, have no full stop, and **do not name the format**:
  `"sample count"`, not `"BCSTM sample count"`. The caller knows what it was opening, and the text is
  shown as `invalid data: sample count`. Use the names of fields and blocks from the format (`MDL0`,
  `IVFC`) when that helps.
- **An index that is not in a list** (`get(5)` of 3 entries) is `Invalid("no such ...")`, whatever the
  list is. Looking something up by a key (a path, a name, a palette number, a hash) gives `Ok(None)` when
  it is not there.

## Recognising files

`Probe` has one rule for all crates, written in the documentation of `cartnip_core::Probe`: a missing
magic number is `No`; a matching magic number and everything cheap to check agreeing is `Certain`; a
matching magic number with something that does not agree is `Likely`; a format without a magic number
is at most `Likely`. Use `Confidence::from_magic` or `Confidence::unmarked`, or the macro
`probe_by_magic!`.

## Shared code

What more than one crate needs lives in `cartnip-core`, not in a copy: `ext_trait!` (the `as_xxx`
method on bytes), `probe_by_magic!`, `trim_zero` (zero-padded text),
`until_zero` (text that ends at a zero, of a bounded length), `be` next to `le` (fixed-size
reads in either byte order), and `pcm` (widening of raw samples).

## Public types that may grow

Enums that a new version of a format may add to are `#[non_exhaustive]`, as are structs with public
fields that are likely to get more. Adding a variant or a field is then not a breaking change, and
a caller has to write `_ =>` or `..`. Plain getters, constructors and other functions that only
compute something are `#[must_use]`.
