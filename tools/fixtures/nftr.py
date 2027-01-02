"""DS fonts: NFTR."""

import pathlib
import random
import subprocess
import sys
import tempfile
from struct import pack

from .common import OUT, TOOLS, save


# Our own code writes the files, as no tool writes NFTR for Python. What they mean is read back by two
# independent readers, each writing a dump next to the file:
#   * Nds4j (turtleisaac/Nds4j at the commit named in the pull request, Java, `NitroFont`), run by
#     tools/DumpNftr.java: `*.nds4j`. Needs NDS4J_CLASSES, a folder with its classes (javac over
#     src/main/java), and java/javac on PATH or in JAVA_HOME/bin.
#   * NintyFont (hadashisora/NintyFont, C++), through tools/NintyFontRef: its NFTR, FINF, CGLP, CWDH and
#     CMAP classes, built with a stub for the Qt class `Glyph`, and the reading functions of cmap.cpp
#     and charwidths.cpp cut out unchanged (cut.py): `*.ninty`. Needs NINTYFONT_SRC (a checkout),
#     FMT_INCLUDE (the `include` folder of fmt 10) and g++.
def nftr_fixtures():
    import os

    r = random.Random(23)

    def block(tag, body):
        return tag + pack("<I", len(body) + 8) + body

    def nftr(version, depth, cell, count, *, widths, maps, cell_widths=False, ext=None, bogus=False):
        """`widths`: ranges (first, last) of the CWDH blocks; `maps`: ("direct", first, last, glyph),
        ("table", first, last, entries) or ("scan", pairs). Blocks start on multiples of 4."""
        packed = -(-cell[0] * cell[1] * depth // 8)
        size = packed + 3 * cell_widths
        blocks, starts = [], []

        def add(tag, body):
            starts.append(sum(len(b) + (-len(b)) % 4 for b in blocks))
            blocks.append(block(tag, body))

        finf = pack("<BBHbBBB", 0, 12, 0, 1, 7, 8, 1) + bytes(12)
        if ext:
            finf += bytes(ext) + b"\0"
        add(b"FNIF", finf)
        cells = b""
        for _ in range(count):
            cells += bytes([r.randrange(-2, 3) & 255, r.randrange(1, 9), r.randrange(4, 12)]) * cell_widths
            cells += bytes(r.randrange(256) for _ in range(packed))
            cells += bytes(size - packed - 3 * cell_widths)
        add(b"PLGC", bytes([cell[0], cell[1]]) + pack("<HbBBB", size, 9, 10, depth, 0) + cells)
        for first, last in widths:
            entries = b"".join(bytes([r.randrange(-3, 4) & 255, r.randrange(0, 13), r.randrange(0, 15)]) for _ in range(first, last + 1))
            add(b"HDWC", pack("<HHI", first, last, 0) + entries)
        for m in maps:
            if m[0] == "direct":
                add(b"PAMC", pack("<HHHHI", m[1], m[2], 0, 0, 0) + pack("<HH", m[3], 0))
            elif m[0] == "table":
                add(b"PAMC", pack("<HHHHI", m[1], m[2], 1, 0, 0) + pack(f"<{len(m[3])}H", *m[3]))
            else:
                add(b"PAMC", pack("<HHHHI", 0, 0xFFFF, 2, 0, 0) + pack("<H", len(m[1])) + b"".join(pack("<HH", *p) for p in m[1]))
        body = bytearray(b"".join(b + bytes(-len(b) % 4) for b in blocks[:-1]) + blocks[-1])
        # Pointers are to the contents of a block; the last block of a kind has a next of 0.
        at = lambda i: 16 + starts[i] + 8
        kinds = [b[:4] for b in blocks]
        widths_at, maps_at = (kinds.index(k) if k in kinds else None for k in (b"HDWC", b"PAMC"))
        body[8 + 8:8 + 12] = pack("<I", at(1))
        if widths_at is not None:
            body[8 + 12:8 + 16] = pack("<I", at(widths_at))
        if maps_at is not None:
            body[8 + 16:8 + 20] = pack("<I", at(maps_at))
        for tag in (b"HDWC", b"PAMC"):
            idx = [i for i, k in enumerate(kinds) if k == tag]
            for a, b in zip(idx, idx[1:]):
                nxt = 4 if tag == b"HDWC" else 8
                body[starts[a] + 8 + nxt:starts[a] + 8 + nxt + 4] = pack("<I", 0x10 if bogus and tag == b"HDWC" else at(b))
        return b"RTFN" + pack("<HHIHH", 0xFEFF, version, 16 + len(body), 16, len(blocks)) + bytes(body)

    table = [r.choice([0xFFFF, r.randrange(60)]) for _ in range(0x3050 - 0x3040 + 1)]
    files = {
        # Three kinds of map, an overlapping one (the first wins), two width blocks, odd block sizes.
        "font.nftr": nftr(0x0101, 2, (9, 13), 60, widths=[(0, 29), (30, 59)],
                          maps=[("direct", 0x20, 0x50, 0), ("table", 0x3040, 0x3050, table),
                                ("direct", 0x40, 0x60, 6), ("scan", [(0x4E00, 5), (0x20, 39), (0x9FFF, 7)])]),
        # One bit a pixel, height, width and ascent in FINF, one width block, nothing else.
        "font_1bit.nftr": nftr(0x0102, 1, (7, 9), 23, widths=[(0, 22)], maps=[("direct", 0x30, 0x46, 0)], ext=(10, 8, 7)),
        # No widths and no maps at all.
        "font_bare.nftr": nftr(0x0100, 2, (5, 5), 3, widths=[], maps=[]),
        # The widths in the cells, and width blocks that mean nothing, as in the fonts of Pokemon Black.
        "font_cells.nftr": nftr(0x0101, 2, (12, 15), 100, widths=[(0x0d0b, 0x000c), (0, 0)], bogus=True, cell_widths=True,
                                maps=[("direct", 0x20, 0x7E, 0), ("scan", [(0x3042, 95), (0x3044, 96)])]),
    }
    for name, data in files.items():
        save(name, data)
    plain = [n for n in files if n != "font_cells.nftr"]
    java = pathlib.Path(os.environ.get("JAVA_HOME", "")) / "bin"
    java, javac = (str(java / x) if (java / x).exists() else x for x in ("java", "javac"))
    here = TOOLS
    with tempfile.TemporaryDirectory() as tmp:
        classes = os.environ["NDS4J_CLASSES"]
        subprocess.run([javac, "-cp", classes, "-d", tmp, str(here / "DumpNftr.java")], check=True)
        for name in plain:
            dump = subprocess.run([java, "-cp", f"{classes}:{tmp}", "DumpNftr", str(OUT / name)], check=True,
                                  capture_output=True, text=True).stdout
            save(name + ".nds4j", dump.encode())
        ref, src, fmt = here / "NintyFontRef", os.environ["NINTYFONT_SRC"], os.environ["FMT_INCLUDE"]
        subprocess.run([sys.executable, "-I", str(ref / "cut.py"), src, tmp], check=True)
        fonts = f"{src}/formats/NFTR"
        subprocess.run(["g++", "-std=c++17", "-O1", "-w", "-fpermissive", "-DFMT_HEADER_ONLY", f"-I{ref}/shim", f"-I{fmt}", f"-I{src}",
                        f"-I{fonts}", f"-I{fonts}/CWDH", f"-I{fonts}/CMAP", str(ref / "DumpNftr.cpp"), str(ref / "stubs.cpp"),
                        *(str(p) for p in pathlib.Path(tmp).glob("*.cpp")), *(f"{fonts}/{n}.cpp" for n in ("nftr", "finf", "cglp")),
                        f"{fonts}/CWDH/cwdh.cpp", f"{fonts}/CMAP/cmapentry.cpp",
                        *(f"{src}/binarytools/{n}.cpp" for n in ("binaryreader", "endianness", "bitreader")),
                        "-Wl,--unresolved-symbols=ignore-all", "-o", f"{tmp}/dump"], check=True)
        for name in files:
            dump = subprocess.run([f"{tmp}/dump", str(OUT / name)], check=True, capture_output=True, text=True).stdout
            save(name + ".ninty", dump.encode())


nftr_fixtures()
