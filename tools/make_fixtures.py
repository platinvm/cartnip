"""Writes testdata. Everything in it is synthetic: no game data is involved.

An independent implementation writes each file, or has to read back what this script wrote, so the
Rust tests do not just agree with themselves.

    pip install ndspy==4.2.0 nlzss11==1.10 texture2ddecoder==1.0.6 audioop-lts==0.3.1 oead==1.3.0 pyctr==0.7.6

The files of each crate or format are written by one module in tools/fixtures/: a new crate adds
`tools/fixtures/<name>.py` and edits nothing else. Modules whose name starts with `_`, and
`common.py`, are helpers and write nothing on their own. A module runs when it is imported, which
happens once, so one that needs names from another imports it (`from .ncch import ...`), and the
other runs first. Modules that use the shared random generator (lz10 to gba) import each the one
before it, to keep the order that fixes their output.

    python3 tools/make_fixtures.py            # every module, in alphabetical order
    python3 tools/make_fixtures.py lz10 gba   # only these (and what they import)
    python3 tools/make_fixtures.py --list

The reference tools each module needs (environment variables, programs on PATH) are named in the
comments at the top of the module. A module whose tool is missing stops the run with its error.
"""
import importlib
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parent))


def modules():
    folder = pathlib.Path(__file__).parent / "fixtures"
    return sorted(p.stem for p in folder.glob("*.py") if not p.stem.startswith("_") and p.stem != "common")


def main(args):
    available = modules()
    if args == ["--list"]:
        print("\n".join(available))
        return 0
    unknown = [a for a in args if a not in available]
    if unknown:
        print(f"unknown: {' '.join(unknown)}; the modules are: {' '.join(available)}", file=sys.stderr)
        return 2
    for name in args or available:
        importlib.import_module(f"fixtures.{name}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
