"""BCFNT."""

import random
import subprocess
from struct import pack

from .common import OUT, save


# Written here, as no installed tool writes BCFNT. Read back by two other programs: `bcfnt2charset`
# of dnasdw's 3dsfont (commit a672464, built with -fpermissive; BCFNT2CHARSET names it), which writes
# the character of each glyph, and libctru's font.c (commit b6a1487; CTRU_FONT_DUMP names a 32-bit
# program that runs its fontFixPointers, fontGlyphIndexFromCodePoint, fontGetCharWidthInfo and
# fontCalcGlyphPos on the file from standard input, and prints one line "glyph left glyph_width
# advance sheet x y" for every glyph, then "#", then one line "code glyph" for every code).
def bcfnt(rng, alter, default, cells, sheets, widths, maps, format=11, grid=(4, 3), dims=(64, 64), bits=4):
    """A BCFNT. `widths` is a list of (first glyph, [(left, glyph, advance)]), `maps` a list of
    (first code, last code, method, data)."""
    block = lambda magic, body: magic + pack("<I", 8 + (len(body) + 3) // 4 * 4) + body.ljust((len(body) + 3) // 4 * 4, b"\0")
    size = dims[0] * dims[1] * bits // 8
    sheet_data = b"".join(rng.randbytes(size) for _ in range(sheets))
    tglp_head = pack("<BBbBIHHHHHHI", *cells, size, sheets, format, *grid, *dims, 0x80)
    tglp = block(b"TGLP", tglp_head.ljust(0x80 - 0x3C, b"\0") + sheet_data)
    # Pointers are to the contents of a block, which follows its 8 bytes.
    at = 0x14 + 0x20 + len(tglp)
    cwdh_at, blocks = [], []
    for i, (first, entries) in enumerate(widths):
        cwdh_at.append(at + 8)
        nxt = at + 8 + (8 + len(entries) * 3 + 3) // 4 * 4 + 8 if i < len(widths) - 1 else 0
        body = pack("<HHI", first, first + len(entries) - 1, nxt) + b"".join(pack("<bBb", *e) for e in entries)
        blocks.append(block(b"CWDH", body)); at += len(blocks[-1])
    cmap_at = []
    for i, (first, last, method, data) in enumerate(maps):
        cmap_at.append(at + 8)
        body = pack("<HHHH", first, last, method, 0)
        nxt = at + 8 + (12 + len(data) + 3) // 4 * 4 + 8 if i < len(maps) - 1 else 0
        blocks.append(block(b"CMAP", body + pack("<I", nxt) + data)); at += len(blocks[-1])
    finf = block(b"FINF", pack("<BbHbBbBIIIBBBx", 1, 20, alter, *default, 1, 0x3C, cwdh_at[0], cmap_at[0], 20, 18, 16))
    body = finf + tglp + b"".join(blocks)
    return b"CFNT" + pack("<HHIII", 0xFEFF, 0x14, 0x03000000, 0x14 + len(body), 2 + len(blocks)) + body


def bcfnt_fixtures():
    import os

    def random_widths(first, count):
        return first, [(rng.randint(-3, 3), rng.randint(0, 12), rng.randint(0, 14)) for _ in range(count)]

    import collections

    rng = random.Random(16)
    table = pack("<16H", *[0xFFFF if i % 5 == 3 else 40 + i % 9 for i in range(16)])
    scan = pack("<H", 3) + b"".join(pack("<HH", *pair) for pair in [(0x3042, 7), (0x3041, 9), (0x30A2, 12)])
    maps = [(0x20, 0x2F, 0, pack("<H", 1)), (0x30, 0x3F, 1, table), (0x3040, 0x30FF, 2, scan)]
    # The second value says whether the maps are disjoint, which bcfnt2charset needs: it writes
    # every map, where libctru (and the game) use the first that has the code.
    files = {
        # Three kinds of map, and two width blocks.
        "maps.bcfnt": (bcfnt(rng, 5, (1, 9, 10), (12, 14, 11, 12), 4, [random_widths(0, 10), random_widths(20, 15)], maps), True),
        "overlap.bcfnt": (bcfnt(rng, 5, (1, 9, 10), (12, 14, 11, 12), 4, [random_widths(0, 30)],
                                maps + [(0x28, 0x35, 0, pack("<H", 20))]), False),
        "la4.bcfnt": (bcfnt(rng, 0xFFFF, (0, 8, 9), (7, 9, 8, 8), 1, [random_widths(0, 12)],
                            [(0x41, 0x4C, 0, pack("<H", 0))], format=9, grid=(4, 3), dims=(40, 32), bits=8), True),
        "rgba8.bcfnt": (bcfnt(rng, 3, (-2, 6, 4), (10, 10, 9, 10), 2, [random_widths(0, 6), random_widths(6, 6)],
                              [(0xFF, 0x10F, 0, pack("<H", 2)), (0x1000, 0x1003, 1, pack("<4H", 0, 1, 0xFFFF, 4))],
                              format=0, grid=(3, 2), dims=(36, 24), bits=32), True),
    }
    for name, (data, disjoint) in files.items():
        save(name, data)
        if disjoint:
            subprocess.run([os.environ["BCFNT2CHARSET"], OUT / name, OUT / (name + ".charset")], check=True)
        out = subprocess.run([os.environ["CTRU_FONT_DUMP"]], input=data, check=True, capture_output=True).stdout.decode()
        glyphs, codes = out.split("#\n")
        # Only the codes that have a glyph of their own: the others give the alternate glyph.
        default = collections.Counter(int(line.split()[1]) for line in codes.splitlines()).most_common(1)[0][0]
        own = [line for line in codes.splitlines() if int(line.split()[1]) != default]
        save(name + ".ctru", (glyphs + "#\n" + "\n".join(own) + "\n").encode())


bcfnt_fixtures()
