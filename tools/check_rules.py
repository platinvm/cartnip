#!/usr/bin/env python3
"""Checks the rules for merging into main that a program can check. See CONTRIBUTING.md.

Usage: check_rules.py BASE    (the commit to compare with, such as origin/main)

The pull request description is read from PR_BODY. Without it, that part is skipped.
"""

import os
import re
import subprocess
import sys
import tomllib

EVIDENCE = ["Compared with", "Damaged files", "Real files tried"]


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def crates(commit):
    """The folder of every crate in a commit, with its version."""
    found = {}
    for path in git("ls-tree", "-r", "-z", "--name-only", commit).split("\0"):
        if path == "Cargo.toml" or path.endswith("/Cargo.toml"):
            package = tomllib.loads(git("show", f"{commit}:{path}")).get("package")
            if package:
                found[os.path.dirname(path)] = package.get("version")
    return found


def parse(version):
    """A version as numbers, or None if it is missing, inherited or not X.Y.Z."""
    if isinstance(version, str) and re.fullmatch(r"\d+\.\d+\.\d+", version):
        return tuple(map(int, version.split(".")))
    return None


def owner(path, folders):
    """The innermost crate folder that holds a file."""
    holding = [f for f in folders if f == "" or path.startswith(f + "/")]
    return max(holding, key=len, default=None)


def check(base, body):
    errors = []
    old, new = crates(base), crates("HEAD")
    changed = [p for p in git("diff", "--no-renames", "--name-only", "-z", base, "HEAD").split("\0") if p]
    touched = sorted({owner(p, new) for p in changed} - {None})

    for folder in touched:
        name, version = folder or "the root crate", parse(new[folder])
        if version is None:
            errors.append(f"{name}: needs its own version, written as X.Y.Z")
            continue
        text = new[folder]
        if folder not in old:
            if text != "0.1.0":
                errors.append(f"{name}: a new crate starts at 0.1.0, not {text}")
        elif version <= (parse(old[folder]) or (0, 0, 0)):
            errors.append(f"{name}: changed, but its version did not go up from {old[folder]}")
        log = os.path.join(folder, "CHANGELOG.md")
        listed = log in git("ls-tree", "-r", "-z", "--name-only", "HEAD").split("\0")
        if not listed or not re.search(
            rf"^## \[?{re.escape(text)}\]?(\s|$)", git("show", f"HEAD:{log}"), re.M
        ):
            errors.append(f"{name}: CHANGELOG.md needs a '## {text}' section")

    if touched and body is not None:
        for field in EVIDENCE:
            if not re.search(rf"^- {field}[^:\n]*:[ \t]*\S", body, re.M):
                errors.append(f"pull request description: fill in '{field}'")
    return errors


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    problems = check(sys.argv[1], os.environ.get("PR_BODY"))
    for problem in problems:
        print(f"error: {problem}")
    sys.exit(1 if problems else 0)
