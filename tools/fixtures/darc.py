"""3DS archives: DARC."""

import random
from struct import pack

from .common import OUT, save
from ._pk3ds import pk3ds_ref


# Our own code writes the archives, and the list of paths and files that went into each one
# (`*.files`, as for SARC). What the entries mean is read by pk3DS's own DARC class (see GARC above):
# `Pk3dsRef darc-dump` writes `*.dump`, with each entry's name, directory end or file offset and
# length, and the bytes of each file.
def darc_fixtures():
    r = random.Random(13)
    blob = lambda n: bytes(r.randrange(256) for _ in range(n))

    def darc(tree, align):
        """`tree` maps names to bytes (files) or to dicts (directories)."""
        entries, names = [], [""]  # what is stored: [is_dir, name index, parent/offset, end/size, data]
        entries.append([True, 0, 0, None, b""])
        names.append(".")
        entries.append([True, 1, 0, None, b""])
        listing = []

        def add(tree, parent, prefix):
            for name, node in tree.items():
                names.append(name)
                if isinstance(node, dict):
                    at = len(entries)
                    entries.append([True, len(names) - 1, parent, None, b""])
                    add(node, at, prefix + name + "/")
                    entries[at][3] = len(entries)
                else:
                    entries.append([False, len(names) - 1, 0, len(node), node])
                    listing.append((prefix + name, node))

        add(tree, 1, "./")
        entries[0][3] = entries[1][3] = len(entries)
        offsets, text = [], b""
        for name in names:
            offsets.append(len(text))
            text += (name + "\0").encode("utf-16-le")
        table = len(entries) * 12 + len(text)
        start = 0x1C + table + -(0x1C + table) % align
        data, rows = b"", b""
        for is_dir, name, a, b, content in entries:
            if not is_dir:
                data += bytes(-len(data) % 4)  # every file starts on a word
                a = start + len(data)
                data += content
            rows += pack("<III", offsets[name] | is_dir << 24, a, b)
        head = b"darc" + pack("<HHIIIII", 0xFEFF, 0x1C, 0x01000000, start + len(data), 0x1C, table, start)
        return head + rows + text + bytes(start - 0x1C - table) + data, listing

    sub = {"b.bin": blob(33), "deep": {"c.bin": blob(5), "empty.bin": b""}, "d.bin": blob(64)}
    trees = {
        "tree.darc": ({"a.bin": blob(10), "sub": sub, "e.bin": b"", "\u00fcn\u00ef.bin": blob(7), "last": {"z": blob(3)}}, 4),
        "tree_aligned.darc": ({"a.bin": blob(10), "sub": sub, "\u65e5\u672c": {"k.bin": blob(9)}}, 0x80),
        "flat.darc": ({f"{i}.bin": blob(i * 5) for i in range(6)}, 0x20),
        "empty.darc": ({}, 4),
    }
    files = {}
    for name, (tree, align) in trees.items():
        data, listing = darc(tree, align)
        files[name] = data
        save(name, data)
        save(name + ".files", b"".join(pack("<I", len(p.encode())) + p.encode() + pack("<I", len(c)) + c for p, c in listing))
    dump = pk3ds_ref("darc-dump", *(OUT / n for n in files))
    assert "error" not in dump
    for name in files:
        save(name + ".dump", (dump.split(f"== {name}\n", 1)[1].split("\n== ", 1)[0].rstrip("\n") + "\n").encode())


darc_fixtures()
