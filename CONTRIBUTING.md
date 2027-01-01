# How work gets in

`main` is the trunk. What is on it may be incomplete, but it has been verified and approved.

1. Take the next crate from the [roadmap](ROADMAP.md).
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

## Commit messages

`feat(lz10): ...`, `fix(lz10): ...`, or `test`, `docs` and `chore` for the rest. Add `!` for a breaking
change. Use the body to say why, when that is not obvious.
