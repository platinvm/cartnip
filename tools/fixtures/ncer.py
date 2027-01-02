"""DS cells: NCER."""

import pathlib
import random
import subprocess
import tempfile
from struct import pack

from .common import OUT, TOOLS, save
from ._nitro import nitro


# Our own code writes the files, as ndspy cannot. What the objects and cells mean is read by
# Nds4j 1.0.0 (io.github.turtleisaac:Nds4j, Java), which tools/DumpNcer.java runs on each file to
# write `*.dump`. Needs NDS4J_JAR (the jar from Maven Central) and java/javac on PATH or in
# JAVA_HOME/bin.
def ncer_fixtures():
    import os

    r = random.Random(7)

    def objects(n):
        out = b""
        for _ in range(n):
            affine = r.randrange(3) == 0
            attr0 = r.randrange(256) | affine << 8 | r.randrange(2) << 9 | r.randrange(3) << 10
            attr0 |= r.randrange(2) << 12 | r.randrange(2) << 13 | r.randrange(3) << 14
            attr1 = r.randrange(512) | r.randrange(32) << 9 | r.randrange(4) << 14
            out += pack("<HHH", attr0, attr1, r.randrange(1 << 16))
        return out

    def ncer(bounds, counts, mapping=0, labels=False):
        table, objs = b"", b""
        for n in counts:
            table += pack("<HHI", n, r.randrange(1 << 16) & 0xFF00 | 0, len(objs))
            if bounds:
                table += pack("<4h", *(r.randrange(-200, 200) for _ in range(4)))
            objs += objects(n)
        head = pack("<HHIIIII", len(counts), int(bounds), 0x18, mapping, 0, 0, 0)
        sections = [(b"KBEC", head + table + objs + bytes(-len(objs) % 4))]
        if labels:
            names = b"".join(b"cell%d\0" % i for i in range(len(counts)))
            offsets = pack(f"<{len(counts)}I", *(sum(len(b"cell%d\0" % j) for j in range(i)) for i in range(len(counts))))
            sections += [(b"LBAL", offsets + names + bytes(-len(names) % 4)), (b"TXEU", pack("<I", 0))]
        return nitro(b"RECN", *sections)

    files = {
        "cells.ncer": ncer(True, [3, 0, 1, 8, 2, 5, 1, 1]),
        "cells_small.ncer": ncer(False, [2, 6, 0, 4, 1], mapping=2),
        "cells_named.ncer": ncer(True, [2, 3, 1], mapping=4, labels=True),
        "cells_none.ncer": ncer(False, []),
    }
    for name, data in files.items():
        save(name, data)
    jar = os.environ["NDS4J_JAR"]
    java = pathlib.Path(os.environ.get("JAVA_HOME", "")) / "bin"
    java, javac = (str(java / x) if (java / x).exists() else x for x in ("java", "javac"))
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run([javac, "-cp", jar, "-d", tmp, str(TOOLS / "DumpNcer.java")], check=True)
        dump = subprocess.run([java, "-cp", f"{jar}:{tmp}", "DumpNcer", *(str(OUT / n) for n in files)],
                              check=True, capture_output=True, text=True).stdout
    assert "error" not in dump
    for name in files:
        head = f"file {name}\n"
        body = dump.split(head, 1)[1].split("file ", 1)[0]
        save(name + ".dump", body.encode())


ncer_fixtures()
