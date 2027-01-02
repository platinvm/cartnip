"""BCLAN."""

import os
import pathlib
import subprocess
import tempfile
from struct import pack

from .common import save


# Written here, as no installed tool writes a BCLAN. Read back by the CLAN reader of Switch-Toolbox
# (KillzXGaming, GPL-3.0, BCLAN.cs, commit cadd6f79a76e8c26931bd1b3d3025f9ff6761dcf), run unchanged through
# tools/ToolboxClanRef: TOOLBOX_CLAN_REF names its ToolboxClanRef.dll (build: `python3 cut.py <Switch-Toolbox
# checkout> <cut folder>`, then `dotnet build -c Release -p:Cut=<cut folder> -o <out>` in that folder). It
# prints what it read, one line per item, with floats as their bits; the tests print the same lines from this
# crate's reader and compare. The files were kept only when it took them: it does not read the entries for
# user data, so there are none.
def align(data, n=4):
    return data + bytes(-len(data) % n)


def bclan(sections, version=0x02020000):
    """A BCLAN from (letters, body) pairs; every body is padded to 4 bytes."""
    body = b""
    for magic, data in sections:
        data = align(data)
        body += magic + pack("<I", 8 + len(data)) + data
    return b"CLAN" + pack("<HHIIHH", 0xFEFF, 0x14, version, 0x14 + len(body), len(sections), 0) + body


def pat1(name, groups, start, end, order=2, child=0, between=b"\0\0\0"):
    """The body of `pat1`. Offsets count from the start of the section, 8 bytes before the body."""
    name_at = 0x19 + len(between)
    names = align(name + b"\0")
    groups_at = name_at + len(names)
    head = pack("<HHIIhhB", order, len(groups), name_at, groups_at, start, end, child) + between
    return head + names + b"".join(g.ljust(20, b"\0") for g in groups)


def key(frame, value, slope=None):
    """A key frame: hermite with a slope, else a step with a 16-bit value."""
    if slope is None:
        return pack("<fHH", frame, value, 0)
    return pack("<3f", frame, value, slope)


def curve(index, target, kind, keys):
    """A curve and its key frames, `kind` 0 constant, 1 step, 2 hermite."""
    return pack("<BBBBHHI", index, target, kind, 0, len(keys), 0, 12) + b"".join(keys)


def tag(kind, curves):
    """A tag: its four letters, and the curves after the table of offsets."""
    at, offsets, body = 8 + 4 * len(curves), [], b""
    for c in curves:
        offsets.append(at + len(body))
        body += align(c)
    return kind + bytes([len(curves)]) + bytes(3) + pack(f"<{len(curves)}I", *offsets) + body


def entry(name, target, tags):
    at, offsets, body = 0x18 + 4 * len(tags), [], b""
    for t in tags:
        offsets.append(at + len(body))
        body += align(t)
    return name.ljust(20, b"\0") + bytes([len(tags), target, 0, 0]) + pack(f"<{len(tags)}I", *offsets) + body


def pai1(frames, loop, textures, entries):
    """The body of `pai1`. Offsets of entries count from the section start, those of textures from the table."""
    table_at = 0x14
    names, offsets = b"", []
    for t in textures:
        offsets.append(4 * len(textures) + len(names))
        names += t + b"\0"
    textures_part = align(pack(f"<{len(textures)}I", *offsets) + names)
    entries_at = table_at + len(textures_part)
    at, entry_offsets, body = entries_at + 4 * len(entries), [], b""
    for e in entries:
        entry_offsets.append(at + len(body))
        body += align(e)
    head = pack("<HBBHHI", frames, loop, 0, len(textures), len(entries), entries_at if entries else 0)
    return head + textures_part + pack(f"<{len(entries)}I", *entry_offsets) + body


def bclan_fixtures():
    position = tag(b"CLPA", [
        curve(0, 0, 2, [key(0, 0.0, 1.5), key(10, 25.5, -0.25), key(30, -100.0, 0.0)]),
        curve(0, 1, 2, [key(0, 3.0, 0.0)]),
        curve(0, 8, 1, [key(0, 100), key(15, 0xFFFF)]),
        curve(1, 9, 0, [key(0, 7)]),
    ])
    visible = tag(b"CLVI", [curve(0, 0, 1, [key(0, 0), key(12, 1), key(29, 0)])])
    movement = tag(b"CLTS", [curve(0, 0, 2, [key(0, 0.0, 0.0), key(30, 1.0, 0.0)]), curve(1, 3, 2, [])])
    colors = tag(b"CLMC", [curve(0, i, 1, [key(0, 255 - i), key(30, i)]) for i in range(4)])
    pattern = tag(b"CLTP", [curve(0, 0, 1, [key(0, 0), key(8, 1), key(16, 2)])])
    vertex = tag(b"CLVC", [curve(0, 0x10, 2, [key(0, 255.0, 0.0), key(30, 0.0, -8.5)])])
    files = {
        "layout.bclan": bclan([
            (b"pat1", pat1(b"Open", [b"G_Main", b"G_Sub"], 0, 30, child=1)),
            (b"pai1", pai1(30, 1, [b"tex_a.bclim", b"tex_b.bclim"], [
                entry(b"P_Window", 0, [position, visible, movement]),
                entry(b"M_Window", 1, [colors, pattern, vertex]),
                entry(b"P_Empty", 0, []),
                entry(b"P_Hidden", 0, [tag(b"CLVI", [])]),
            ])),
            (b"usd1", b"\1\2\3\4\5\6\7\x08"),
        ]),
        "minimal.bclan": bclan([(b"pat1", pat1(b"", [], 0, 0)), (b"pai1", pai1(1, 0, [], []))]),
        "animation_only.bclan": bclan([
            (b"pai1", pai1(5, 0, [], [entry(b"P_Only", 0, [tag(b"CLVI", [curve(0, 0, 1, [key(2, 1)])])])])),
        ]),
    }
    with tempfile.TemporaryDirectory() as tmp:
        folder = pathlib.Path(tmp)
        for name, data in files.items():
            save(name, data)
            (folder / name).write_bytes(data)
        run = subprocess.run(["dotnet", os.environ["TOOLBOX_CLAN_REF"], *[folder / n for n in files]],
                             check=True, stdout=subprocess.PIPE, text=True)
        dumps, current = {}, None
        for line in run.stdout.splitlines():
            if line.startswith("file "):
                current = dumps.setdefault(line[5:], [])
            else:
                current.append(line)
        for name in files:
            assert not any(l.startswith("error") for l in dumps[name]), name
            save(name + ".toolbox", ("\n".join(dumps[name]) + "\n").encode())


bclan_fixtures()
