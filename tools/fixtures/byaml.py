"""BYAML."""
import os
import random
import struct
import sys

from .common import save


# oead 1.3.0 (a community library by zeldamods, GPL-2+) writes every file. Each file is then read by oead and by
# the byml 2.4.5.post1 package (pure Python, GPL-2+, its own parser: it shares no code with oead), which
# must both give what was written. REF_SITE names the site-packages folder of a throwaway venv that holds
# byml (and sortedcontainers and PyYAML). `*.dump` is what was read, one node per line: `null`, `bool 1`,
# `int`, `uint`, `int64`, `uint64` in decimal, `float` and `double` as their bits in hex, `str` and `bin`
# as hex, `array N` and `hash N` followed by their children one level deeper (a hash entry is `key HEX`
# and then its child, entries sorted by key bytes). The first line is `big 0|1 version N`.
def byaml_fixtures():
    import struct, sys
    import oead
    sys.path.append(os.environ["REF_SITE"])
    import byml as byml_py

    def bits(fmt, x):
        return struct.pack(">" + fmt, x).hex()

    def lines(node, depth=0):
        pad = "  " * depth
        kind = node[0] if isinstance(node, tuple) else None
        if node is None:
            yield pad + "null"
        elif isinstance(node, bool):
            yield pad + f"bool {int(node)}"
        elif isinstance(node, str):
            yield pad + "str " + node.encode().hex()
        elif isinstance(node, bytes):
            yield pad + "bin " + node.hex()
        elif kind in ("int", "uint", "int64", "uint64"):
            yield pad + f"{kind} {node[1]}"
        elif kind == "float":
            yield pad + "float " + bits("f", node[1])
        elif kind == "double":
            yield pad + "double " + bits("d", node[1])
        elif isinstance(node, list):
            yield pad + f"array {len(node)}"
            for child in node:
                yield from lines(child, depth + 1)
        else:
            yield pad + f"hash {len(node)}"
            for key in sorted(node, key=lambda k: k.encode()):
                yield pad + "  key " + key.encode().hex()
                yield from lines(node[key], depth + 2)

    def to_oead(node):
        kind = node[0] if isinstance(node, tuple) else None
        if kind:
            return {"int": oead.S32, "uint": oead.U32, "int64": oead.S64, "uint64": oead.U64,
                    "float": oead.F32, "double": oead.F64}[kind](node[1])
        if isinstance(node, bytes):
            return oead.Bytes(node)
        if isinstance(node, list):
            return oead.byml.Array([to_oead(c) for c in node])
        if isinstance(node, dict):
            return oead.byml.Hash({k: to_oead(v) for k, v in node.items()})
        return node

    def from_oead(node):
        for kind, cls in (("int", oead.S32), ("uint", oead.U32), ("int64", oead.S64), ("uint64", oead.U64),
                          ("float", oead.F32), ("double", oead.F64)):
            if type(node) is cls:
                return (kind, node.v)
        if type(node) is oead.Bytes:
            return bytes(node)
        if isinstance(node, oead.byml.Array):
            return [from_oead(c) for c in node]
        if isinstance(node, oead.byml.Hash):
            return {k: from_oead(v) for k, v in node.items()}
        return node

    def from_py(node):
        for kind, cls in (("int", byml_py.byml.Int), ("uint", byml_py.byml.UInt), ("int64", byml_py.byml.Int64),
                          ("uint64", byml_py.byml.UInt64), ("float", byml_py.byml.Float),
                          ("double", byml_py.byml.Double)):
            if type(node) is cls:
                return (kind, node.real if kind in ("float", "double") else int(node))
        if isinstance(node, list):
            return [from_py(c) for c in node]
        if isinstance(node, dict):
            return {k: from_py(v) for k, v in node.items()}
        return node

    def f32(x):
        return struct.unpack(">f", struct.pack(">f", x))[0]

    def byaml(name, root, big=False, version=2):
        data = save(name, bytes(oead.byml.to_binary(to_oead(root), big, version)))
        want = "\n".join(lines(root)) + "\n"
        # The three of them agree: what was meant, oead's reader and byml's.
        assert "\n".join(lines(from_oead(oead.byml.from_binary(data)))) + "\n" == want, name
        if not (big and version == 1):  # byml refuses a big-endian version 1, oead writes and reads it
            assert "\n".join(lines(from_py(byml_py.Byml(data).parse()))) + "\n" == want, name
        save(name + ".dump", f"big {int(big)} version {version}\n{want}".encode())

    own = random.Random(3)
    everything = {
        "bool_true": True, "bool_false": False, "null": None,
        "int": ("int", -123456), "int_min": ("int", -2**31), "int_max": ("int", 2**31 - 1),
        "uint": ("uint", 0xDEADBEEF), "uint_zero": ("uint", 0),
        "float": ("float", f32(-1.5)), "float_small": ("float", f32(1e-30)), "float_inf": ("float", float("inf")),
        "int64": ("int64", -2**63), "int64_small": ("int64", 5), "uint64": ("uint64", 2**64 - 1),
        "double": ("double", 3.141592653589793), "double_neg": ("double", -0.0),
        "string": "hello", "empty": "", "unicode": "h\u00e9llo \u65e5\u672c \U0001f600",
        "long": "x" * 4095, "binary": bytes(own.randrange(256) for _ in range(37)), "empty_binary": b"",
        "empty_array": [], "empty_hash": {},
        "array": [("int", 1), "two", ("float", f32(3.0)), [("uint", 4)], {"five": True}],
        "hash": {"a": {"b": {"c": ("int", 1)}}, "": "empty key", "z": [None, None]},
    }
    for big in (False, True):
        for version in (1, 2, 3, 4):
            byaml(f"types.v{version}.{'be' if big else 'le'}.byml", everything, big, version)
    # Types in an array: its type bytes are padded to four, so try every remainder.
    for n in (1, 2, 3, 4, 5, 255, 256, 300):
        byaml(f"array{n}.byml", [("int", i) if i % 3 else ("uint", i) if i % 2 else str(i) for i in range(n)])
    byaml("array_root.be.byml", [{"k": [("int", 1)]}, [], "s"], True, 3)
    byaml("keys.byml", {f"key{i:04d}": f"value{i % 50}" for i in range(700)})
    byaml("keys.be.byml", {f"{i}": ("int", i) for i in range(300)}, True)
    byaml("empty_hash.byml", {})
    byaml("empty_array.byml", [])
    byaml("empty.byml", None)
    # Aligned binary and the other node types that oead 1.3.0 cannot read or write are not covered.
    deep = ("int", 7)
    for i in range(60):
        deep = [deep, "s"] if i % 2 else {f"k{i}": deep}
    byaml("deep.byml", deep)


byaml_fixtures()
