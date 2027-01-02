# How work gets in

`main` is the trunk. What is on it may be incomplete, but it has been verified and approved.

1. Take the next format marked *not started* in the [roadmap](ROADMAP.md), and update its row when
   the crate is merged.
2. Start a short branch from `main`, named `feature/<crate>`. If the crate needs others that are not
   merged yet, merge their branches into it.
3. Build it in small commits that each pass their tests. [docs/design.md](docs/design.md) says what
   to aim for.
4. Open a pull request that says what was verified, and how.
5. Merge it once it is approved, and delete the branch.

## Rules for merging into `main`

**It is verified.**

- Its results match an independent implementation. Tests written next to a parser repeat its
  mistakes, so they are not enough.
- Damaged files give errors: no panics, endless loops, or memory use out of proportion to the file.
- The pull request says which real files were tried, or that none were. Never commit them: they are
  copyrighted. Test files in the repository are synthetic.
- What is missing is written down.

**Its version is right.** Every crate has its own version and changelog from its first commit,
starting at 0.1.0. A pull request that changes a crate also updates both:

| Change | Version |
|---|---|
| Fix or compatible addition | 0.1.0 → 0.1.1 |
| Breaking change | 0.1.0 → 0.2.0 |

Crates that expose types of a crate with a breaking change need a breaking version too.

## Test files

`tools/make_fixtures.py` writes `testdata/`. The files of each crate are written by a module of their
own in `tools/fixtures/`, named after the crate (`lz10.py`) or, when several crates read the same files,
after the family (`ds_graphics.py` for `ncgr`, `nclr` and `nscr`; `spica.py` for `bch` and `cgfx`): a new
crate adds one and edits no shared file. The script finds it by
itself. `python3 tools/make_fixtures.py <name>` runs only that module, and the comments at the top of
each module name the reference tools it needs. Modules that start with `_` are helpers, and
`tools/fixtures/common.py` holds what all share. A module that needs names from another imports it,
and the other then runs first.

## Tests on real games

`cargo test` also runs on real games, if you have them. Put the ROMs in `roms/`, which git ignores, or
name their folder:

```text
CARTNIP_ROMS=~/roms cargo test -p cartnip --features full --test roms
```

A ROM is recognised by its SHA-256, so its file name does not matter. The tests of a ROM that is not there
are skipped, and so are all of them without a folder, as in CI. Nothing of a game is in the repository, only
digests: `crates/base/cartnip/tests/roms/expected.txt` has those of each ROM, and of what ndspy and pyctr find
in it. To add a ROM, put it in the folder and run `python3 tools/rom_digests.py FOLDER`. The digests must come from
there and never from our own crates, which would only agree with themselves.

## What GitHub enforces

`main` only changes through a pull request, for everyone, administrators included. It cannot be
force-pushed or deleted. The `rules` check must pass on top of the latest `main`:

- every changed crate has a higher version, or 0.1.0 if it is new, and a changelog section for it;
- the description says how the change was verified;
- formatting, lints, tests and documentation pass;
- it builds with the oldest supported Rust (`rust-version` in `Cargo.toml`), and without `std`.

A second check, `windows`, builds everything there and tests reading files.

The check cannot tell whether the evidence is true, or whether a change is breaking. That is what the
review is for. To run the first part locally: `python3 tools/check_rules.py origin/main`.

## Commit messages

`feat(lz10): ...`, `fix(lz10): ...`, or `test`, `docs` and `chore` for the rest. Add `!` for a breaking
change. Use the body to say why, when that is not obvious.
