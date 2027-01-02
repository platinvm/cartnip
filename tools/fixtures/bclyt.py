"""BCLYT."""

import pathlib
import subprocess
import tempfile
from struct import pack

from .common import save


# Written here, as no installed tool writes a BCLYT. Read back by the CLYT reader of EveryFileExplorer
# (Gericom, commit f9f00d1, 2015, no licence given), built without its drawing code (EFE_CLYT_DUMP
# names a program that runs that reader unchanged on every file of a folder and writes what it read,
# one line per item, with floats as their bits). The tests print the same lines from this crate's
# reader and compare. Only what that reader can take is written: no texture combiner stages, alpha
# test or blend mode in a material.
def bclyt(sections):
    """A BCLYT from (letters, body) pairs; every body is padded to 4 bytes."""
    body = b""
    for magic, data in sections:
        data = data.ljust((len(data) + 3) // 4 * 4, b"\0")
        body += magic + pack("<I", 8 + len(data)) + data
    return b"CLYT" + pack("<HHIIHH", 0xFEFF, 0x14, 0x02020000, 0x14 + len(body), len(sections), 0) + body


def bclyt_names(names):
    """A `txl1` or `fnl1` body: the count, the offsets from the end of the count, the names."""
    offsets, text = [], b""
    for name in names:
        offsets.append(4 * len(names) + len(text))
        text += name + b"\0"
    return pack("<I", len(names)) + pack(f"<{len(names)}I", *offsets) + text


def bclyt_material(name, textures=(), matrices=(), generators=(), rgba=0):
    flags = len(textures) | len(matrices) << 2 | len(generators) << 4
    data = name.ljust(20, b"\0") + bytes([rgba] * 4) + b"".join(bytes([0x10 * i + rgba] * 4) for i in range(6))
    data += pack("<I", flags)
    for index, wrap_s, min_filter, wrap_t, mag_filter in textures:
        data += pack("<HBB", index, wrap_s | min_filter << 2, wrap_t | mag_filter << 2)
    for move, turn, scale in matrices:
        data += pack("<2ff2f", *move, turn, *scale)
    for kind, source in generators:
        data += pack("<BBH", kind, source, 0)
    return data


def bclyt_pane(name, flags=1, origin=4, alpha=255, extra=0, user=b"", at=(0, 0, 0), turn=(0, 0, 0), scale=(1, 1), size=(16, 16)):
    return pack("<4B", flags, origin, alpha, extra) + name.ljust(16, b"\0") + user.ljust(8, b"\0") + pack("<3f3f2f2f", *at, *turn, *scale, *size)


def bclyt_fixtures():
    import os

    corners = lambda *c: b"".join(bytes(x) for x in c)
    coords = lambda n: b"".join(pack("<8f", *[n + i / 8 for i in range(8)]) for _ in range(1))
    picture = bclyt_pane(b"pic", at=(10, -20, 0.5), size=(64, 32), user=b"ud") + corners((255, 0, 0, 255), (0, 255, 0, 200), (0, 0, 255, 100), (1, 2, 3, 4))
    picture += pack("<HH", 2, 2) + coords(0) + coords(1)
    # A text: 40 bytes of fields, then the string, as UTF-16 with its end.
    text = "Hi \u00dc\u3042".encode("utf-16-le") + b"\0\0"
    textbox = bclyt_pane(b"text", origin=3, alpha=128, size=(120, 20)) + pack("<HHHHBBBBI", 6, 5, 1, 0, 2, 1, 4, 0, 0x4C + 0x28) + bytes([255, 255, 255, 255, 0, 0, 0, 128])
    textbox += pack("<2f2f", 20, 22, 0.5, 1.5) + text
    window = bclyt_pane(b"win", origin=0, size=(100, 50)) + pack("<4H4HBBHII", 16, 16, 16, 32, 8, 8, 8, 8, 1, 1 | 2 << 2, 0, 0x4C + 28, 0x4C + 28 + 52)
    window += corners((9, 9, 9, 9), (8, 8, 8, 8), (7, 7, 7, 7), (6, 6, 6, 6)) + pack("<HH", 3, 1) + pack("<8f", 0, 0, 1, 0, 0, 1, 1, 1) + pack("<I", 0x4C + 28 + 52 + 4) + pack("<HBB", 2, 3, 0)
    group = lambda name, panes: name.ljust(16, b"\0") + pack("<I", len(panes)) + b"".join(p.ljust(16, b"\0") for p in panes)
    materials = [
        bclyt_material(b"none"),
        bclyt_material(b"one", textures=[(1, 1, 1, 2, 0)], rgba=7),
        bclyt_material(b"three", textures=[(0, 0, 0, 0, 0), (2, 2, 1, 1, 1), (1, 1, 0, 2, 1)], matrices=[((1, 2), 0.5, (3, 4)), ((-1, -2), 90, (1, 1))],
                       generators=[(0, 0), (0, 1)], rgba=9),
    ]
    offsets, at = [], 12 + 4 * len(materials)
    for m in materials:
        offsets.append(at)
        at += (len(m) + 3) // 4 * 4
    files = {
        "layout.bclyt": bclyt([
            (b"lyt1", pack("<Iff", 0, 400, 240)),
            (b"txl1", bclyt_names([b"a.bclim", b"bb.bclim", b"ccc.bclim"])),
            (b"fnl1", bclyt_names([b"font.bcfnt", b"other.bcfnt"])),
            (b"mat1", pack("<I", len(materials)) + pack(f"<{len(materials)}I", *offsets) + b"".join(m.ljust((len(m) + 3) // 4 * 4, b"\0") for m in materials)),
            (b"pan1", bclyt_pane(b"root", flags=5, origin=0, size=(400, 240), user=b"ROOT")),
            (b"pas1", b""),
            (b"pic1", picture),
            (b"txt1", textbox),
            (b"bnd1", bclyt_pane(b"bounds", flags=0, origin=8, size=(5, 6))),
            (b"pan1", bclyt_pane(b"parts", origin=1)),
            (b"pas1", b""),
            (b"wnd1", window),
            (b"pae1", b""),
            (b"pae1", b""),
            (b"usd1", b"\1\2\3\4\5\6\7\x08"),
            (b"grp1", group(b"root", [b"pic", b"text"])),
            (b"grs1", b""),
            (b"grp1", group(b"first", [])),
            (b"grp1", group(b"second", [b"bounds"])),
            (b"grs1", b""),
            (b"grp1", group(b"inner", [b"win", b"parts", b"root"])),
            (b"gre1", b""),
            (b"gre1", b""),
        ]),
        "minimal.bclyt": bclyt([
            (b"lyt1", pack("<Iff", 1, 320, 240)),
            (b"pan1", bclyt_pane(b"only")),
            (b"grp1", group(b"all", [b"only"])),
        ]),
    }
    with tempfile.TemporaryDirectory() as tmp:
        folder = pathlib.Path(tmp) / "in"
        folder.mkdir()
        for name, data in files.items():
            save(name, data)
            (folder / name).write_bytes(data)
        subprocess.run(["dotnet", os.environ["EFE_CLYT_DUMP"], folder, pathlib.Path(tmp) / "out"], check=True, stdout=subprocess.DEVNULL)
        for name in files:
            dump = (pathlib.Path(tmp) / "out" / (pathlib.Path(name).stem + ".efe")).read_bytes()
            assert not dump.startswith(b"ERROR"), name
            save(name + ".efe", dump)


bclyt_fixtures()
