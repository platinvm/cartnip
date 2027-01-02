"""DS cell animations: NANR."""

import pathlib
import random
import subprocess
import tempfile
from struct import pack

from .common import OUT, TOOLS, save


# Our own code writes the files, as no tool writes NANR for Python. What they mean is read by Nds4j
# (turtleisaac/Nds4j at the commit named in the pull request, `CellAnimation`), which
# tools/DumpNanr.java runs on each file to write `*.nds4j`. Needs NDS4J_CLASSES (a folder with its
# classes, javac over src/main/java) and java/javac on PATH or in JAVA_HOME/bin.
def nanr_fixtures():
    import os

    r = random.Random(29)

    def nanr(animations, names=None, extra=bytes(8)):
        """`animations`: (element, mode, loop start, frames), each frame (duration, shared with the
        one before); the results are written for each frame."""
        table, frames, pool = b"", b"", b""
        count = 0
        for element, mode, loop, steps in animations:
            table += pack("<HHIII", len(steps), loop, 1 << 16 | element, mode, count * 8)
            previous = None
            for duration, shared in steps:
                if shared and previous is not None:
                    at = previous
                else:
                    at = len(pool)
                    previous = at
                    cell = r.randrange(0x10000)
                    if element == 0:
                        pool += pack("<H", cell)
                    elif element == 2:
                        pool += pack("<HHhh", cell, 0, r.randrange(-300, 300), r.randrange(-300, 300))
                    else:
                        pool += pack("<Hhiihh", cell, r.randrange(-0x8000, 0x8000), r.randrange(-0x20000, 0x20000),
                                     r.randrange(-0x20000, 0x20000), r.randrange(-300, 300), r.randrange(-300, 300))
                frames += pack("<IHH", at, duration, 0xBEEF)
                count += 1
        pool += bytes(-(0x18 + 16 * len(animations) + len(frames) + len(pool)) % 4)
        head = pack("<HHIII", len(animations), count, 0x18, 0x18 + 16 * len(animations), 0x18 + 16 * len(animations) + len(frames))
        sections = [(b"KNBA", head + extra + table + frames + pool)]
        if names is not None:
            strings = b"".join(n + b"\0" for n in names)
            offsets = pack(f"<{len(names)}I", *(sum(len(n) + 1 for n in names[:i]) for i in range(len(names))))
            sections += [(b"LBAL", offsets + strings + bytes(-len(strings) % 4)), (b"TXEU", pack("<I", 1))]
        body = b"".join(m + pack("<I", len(b) + 8) + b for m, b in sections)
        return b"RNAN" + pack("<HHIHH", 0xFEFF, 0x0100, 16 + len(body), 16, len(sections)) + body

    steps = lambda *d: [(x, False) for x in d]
    files = {
        "anims.nanr": nanr(
            [(0, 2, 0, steps(8, 8, 12)), (1, 1, 0, steps(1, 2, 3, 4)), (2, 2, 1, [(5, False), (6, True), (7, True), (1, False)]),
             (0, 3, 0, steps()), (1, 4, 2, steps(9, 9, 9)), (2, 1, 0, steps(255, 65535))],
            [b"CellAnime0", b"walk", b"", b"a b", b"x" * 40, b"last"], extra=pack("<II", 0, 0x48)),
        "anims_bare.nanr": nanr([(0, 1, 0, steps(3)), (1, 2, 1, steps(2, 2))]),
        "anims_none.nanr": nanr([], []),
    }
    for name, data in files.items():
        save(name, data)
    java = pathlib.Path(os.environ.get("JAVA_HOME", "")) / "bin"
    java, javac = (str(java / x) if (java / x).exists() else x for x in ("java", "javac"))
    with tempfile.TemporaryDirectory() as tmp:
        classes = os.environ["NDS4J_CLASSES"]
        subprocess.run([javac, "-cp", classes, "-d", tmp, str(TOOLS / "DumpNanr.java")], check=True)
        dump = subprocess.run([java, "-cp", f"{classes}:{tmp}", "DumpNanr", *(str(OUT / n) for n in files)],
                              check=True, capture_output=True, text=True).stdout
    assert "error" not in dump
    for name in files:
        body = dump.split(f"file {OUT / name}\n", 1)[1].split("file ", 1)[0]
        save(name + ".nds4j", body.encode())


nanr_fixtures()
