# Design ideas

Where the code should go, and why. These are intentions: the first crates will show whether they
hold, and this page changes with them.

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
  audit and to embed.
