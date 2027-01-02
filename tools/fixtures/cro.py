"""3DS modules: CRO."""

import random
import subprocess
import sys
import tempfile
from struct import pack

from .common import OUT, TOOLS, save


# Our own code writes the files, as no tool writes CRO for Python. What they mean is read by the loader
# that wwylele wrote for IDA (github.com/wwylele/IDA_plugin_CRO, cro.py, commit in the pull request),
# which tools/dump_cro.py runs with a stub for IDA and writes to `*.ref`. Needs IDA_CRO_PY (its cro.py).
def cro_fixtures():
    import os
    from struct import unpack

    r = random.Random(31)
    tag = lambda segment, offset: offset << 4 | segment

    def cro(name, *, segments, exports, indexed_exports, modules, named_imports, batches, internal, static=(), tree=3, anonymous_static=1):
        body = bytearray(0x138)
        table = {}

        def put(data, align=4):
            body.extend(bytes(-len(body) % align))
            at = len(body)
            body.extend(data)
            return at

        seg_at = put(bytes(12 * len(segments)))
        at_segment = []
        for kind, size in segments:
            # The zeroed data is not in the file; it gets the size only.
            at_segment.append(put(bytes(r.randrange(256) for _ in range(size)), 0x10) if kind != 3 else 0)
        name_at = put(name + b"\0")
        export_strings = b"".join(n + b"\0" for n, _ in exports)
        es_at = put(export_strings)
        export_at = put(b"".join(pack("<II", es_at + sum(len(n) + 1 for n, _ in exports[:i]), t) for i, (_, t) in enumerate(exports)))
        indexed_at = put(pack(f"<{len(indexed_exports)}I", *indexed_exports))
        tree_at = put(bytes(r.randrange(256) for _ in range(8 * tree)))
        strings = b"".join(n + b"\0" for n in [m[0] for m in modules] + [n for n, _ in named_imports])
        is_at = put(strings)
        string_at = lambda n: is_at + strings.index(n + b"\0")
        batch_at = []
        external = b""
        for batch in batches:
            batch_at.append(len(external))
            for i, (target, kind) in enumerate(batch):
                external += pack("<IBBBBI", target, kind, int(i == len(batch) - 1), 0, 0, r.randrange(0x40))
        ext_at = put(external)
        named_at = put(b"".join(pack("<II", string_at(n), ext_at + batch_at[b]) for n, b in named_imports))
        indexed_imports, anonymous_imports, module_rows = b"", b"", b""
        for n, indexed, anonymous in modules:
            before = (len(indexed_imports), len(anonymous_imports))
            indexed_imports += b"".join(pack("<II", k, ext_at + batch_at[b]) for k, b in indexed)
            anonymous_imports += b"".join(pack("<II", k, ext_at + batch_at[b]) for k, b in anonymous)
            module_rows += pack("<IIIII", string_at(n), before[0], len(indexed), before[1], len(anonymous))
        ii_at = put(indexed_imports)
        ai_at = put(anonymous_imports)
        # The rows of the modules point at the tables just written: fix the offsets in place.
        rows = bytearray(module_rows)
        for i in range(len(modules)):
            row = list(unpack("<IIIII", rows[20 * i:20 * i + 20]))
            row[1] += ii_at
            row[3] += ai_at
            rows[20 * i:20 * i + 20] = pack("<IIIII", *row)
        mod_at = put(bytes(rows))
        sa_at = put(bytes(r.randrange(256) for _ in range(8 * anonymous_static)))
        patches = lambda rows: b"".join(pack("<IBBBBI", t, k, s, 0, 0, sh) for t, k, s, sh in rows)
        int_at = put(patches(internal))
        st_at = put(patches(static))
        size = len(body)
        for i, (kind, s) in enumerate(segments):
            body[seg_at + 12 * i:seg_at + 12 * i + 12] = pack("<III", at_segment[i], s, kind)
        hashes = bytes(r.randrange(256) for _ in range(0x80))
        header = pack("<4s" + "I" * 45, b"CRO0", name_at, 0, 0, size, 0x20 if any(k == 3 for k, _ in segments) else 0, 0, 0,
                      0xFFFFFFFF, tag(0, 0x20), 0xFFFFFFFF, 0xFFFFFFFF, at_segment[0], segments[0][1], at_segment[2], segments[2][1],
                      name_at, len(name) + 1, seg_at, len(segments), export_at, len(exports), indexed_at, len(indexed_exports),
                      es_at, len(export_strings), tree_at, tree, mod_at, len(modules), ext_at, len(external) // 12, named_at,
                      len(named_imports), ii_at, len(indexed_imports) // 8, ai_at, len(anonymous_imports) // 8, is_at, len(strings),
                      sa_at, anonymous_static, int_at, len(internal), st_at, len(static))
        body[0:0x80] = hashes
        body[0x80:0x138] = header
        return bytes(body)

    segments = [(0, 0x100), (1, 0x40), (2, 0x40), (3, 0x30)]
    full = cro(
        b"Fixture", segments=segments,
        exports=[(b"main_entry", tag(0, 0x41)), (b"table", tag(2, 0x10)), (b"_ZN4test3fooEv", tag(0, 0x60))],
        indexed_exports=[tag(0, 0x21), tag(1, 0x8)],
        modules=[(b"DllA", [(5, 0), (9, 1)], [(0x1234, 2)]), (b"DllB", [], [(0xABCDEF, 3), (0x99, 4)])],
        named_imports=[(b"nn_foo", 5), (b"bar", 6)],
        batches=[[(tag(0, 0x10), 2), (tag(0, 0x24), 2)], [(tag(2, 0x8), 2)], [(tag(1, 0x4), 3), (tag(1, 0x8), 2), (tag(2, 0x20), 2)],
                 [(tag(0, 0x30), 2)], [(tag(3, 0x0), 2)], [(tag(2, 0x30), 2), (tag(3, 0x10), 2)], [(tag(0, 0x50), 3)]],
        internal=[(tag(0, 0x40), 2, 1, 0x10), (tag(2, 0x0), 3, 0, 4), (tag(2, 0x4), 2, 3, 0x20), (tag(1, 0x0), 2, 2, 0)],
        static=[(tag(0, 0x8), 2, 0, 0), (tag(0, 0xC), 3, 1, 8)])
    minimal = cro(b"Min", segments=[(0, 0x10), (1, 0), (2, 0x10)], exports=[], indexed_exports=[], modules=[], named_imports=[],
                  batches=[], internal=[], tree=0, anonymous_static=0)
    files = {"module.cro": full, "minimal.cro": minimal}
    for name, data in files.items():
        save(name, data)
    with tempfile.TemporaryDirectory() as tmp:
        dump = subprocess.run([sys.executable, "-I", str(TOOLS / "dump_cro.py"), os.environ["IDA_CRO_PY"],
                               *(str(OUT / n) for n in files)], check=True, capture_output=True, text=True).stdout
    assert "error" not in dump
    for name in files:
        save(name + ".ref", dump.split(f"file {OUT / name}\n", 1)[1].split("file ", 1)[0].encode())


cro_fixtures()
