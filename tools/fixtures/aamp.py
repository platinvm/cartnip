"""AAMP."""
import os
import random
import struct
import sys

from .common import save


# oead 1.3.0 (Nintendo's parameter archive code, GPL-2+) writes every file. Each is then read by oead
# and by the aamp 1.4.1.post1 package (pure Python, GPL-2+, its own parser), which must both give what
# was written (REF_SITE as in the BYAML section). `*.dump` is that tree, in the order of the hashes of
# the names (CRC-32): `aamp PIO_VERSION TYPE_HEX`, then `list CRC` and `object CRC` (children one
# level deeper, lists first) and `param CRC KIND VALUE` with the value as `bool 0|1`, `int` and `u32`
# in decimal, floats as their bits in hex (a vector, color or quaternion is all of them, a curve is
# its two words and 30 floats), strings as hex, buffers as their length and then their items.
def aamp_fixtures():
    import struct, sys, zlib
    import oead
    sys.path.append(os.environ["REF_SITE"])
    import aamp as aamp_py
    from aamp import parameters as pp

    A = oead.aamp

    def crc(name):
        return zlib.crc32(name.encode())

    def fbits(x):
        return struct.pack(">f", x).hex()

    def f32(x):
        return struct.unpack(">f", struct.pack(">f", x))[0]

    # (kind, value) pairs are what is meant; a curve is (a, b, 30 floats).
    def payload(kind, v):
        if kind == "bool":
            return str(int(v))
        if kind in ("int", "u32"):
            return str(v)
        if kind == "f32":
            return fbits(v)
        if kind in ("vec2", "vec3", "vec4", "color", "quat"):
            return " ".join(fbits(x) for x in v)
        if kind.startswith("string"):
            return v.encode().hex()
        if kind.startswith("curve"):
            return " ".join(f"{c[0]} {c[1]} " + " ".join(fbits(x) for x in c[2]) for c in v)
        if kind == "bufferint" or kind == "bufferu32":
            return " ".join([str(len(v))] + [str(x) for x in v])
        if kind == "bufferf32":
            return " ".join([str(len(v))] + [fbits(x) for x in v])
        if kind == "bufferbinary":
            return f"{len(v)} " + v.hex()
        raise ValueError(kind)

    def lines(plist, depth=0):
        pad = "  " * depth
        for name in sorted(plist["lists"], key=crc):
            yield f"{pad}list {crc(name)}"
            yield from lines(plist["lists"][name], depth + 1)
        for name in sorted(plist["objects"], key=crc):
            yield f"{pad}object {crc(name)}"
            for p in sorted(plist["objects"][name], key=crc):
                kind, v = plist["objects"][name][p]
                yield f"{pad}  param {crc(p)} {kind} {payload(kind, v)}"

    def to_oead_param(kind, v):
        def vec(cls, fields):
            o = cls()
            for f, x in zip(fields, v):
                setattr(o, f, x)
            return o
        if kind == "bool":
            return A.Parameter(bool(v))
        if kind == "f32":
            return A.Parameter(oead.F32(v))
        if kind == "int":
            return A.Parameter(oead.S32(v))
        if kind == "u32":
            return A.Parameter(oead.U32(v))
        if kind == "vec2":
            return A.Parameter(vec(oead.Vector2f, "xy"))
        if kind == "vec3":
            return A.Parameter(vec(oead.Vector3f, "xyz"))
        if kind == "vec4":
            return A.Parameter(vec(oead.Vector4f, "xyzt"))
        if kind == "color":
            return A.Parameter(vec(oead.Color4f, "rgba"))
        if kind == "quat":
            return A.Parameter(vec(oead.Quatf, "abcd"))
        if kind in ("string32", "string64", "string256"):
            return A.Parameter({"string32": oead.FixedSafeString32, "string64": oead.FixedSafeString64,
                                "string256": oead.FixedSafeString256}[kind](v))
        if kind == "stringref":
            return A.Parameter(v)
        if kind.startswith("curve"):
            curves = []
            for a, b, floats in v:
                c = oead.Curve()
                c.a, c.b, c.floats = a, b, list(floats)
                curves.append(c)
            return A.Parameter(curves)
        if kind == "bufferint":
            return A.Parameter(oead.BufferInt(v))
        if kind == "bufferu32":
            return A.Parameter(oead.BufferU32(v))
        if kind == "bufferf32":
            return A.Parameter(oead.BufferF32(v))
        if kind == "bufferbinary":
            return A.Parameter(oead.Bytes(v))
        raise ValueError(kind)

    def to_oead_list(plist, target):
        for name, sub in plist["lists"].items():
            inner = A.ParameterList()
            to_oead_list(sub, inner)
            target.lists[name] = inner
        for name, params in plist["objects"].items():
            obj = A.ParameterObject()
            for p, (kind, v) in params.items():
                obj.params[p] = to_oead_param(kind, v)
            target.objects[name] = obj

    # What oead and aamp read, in the same terms (the names are hashes, so only hashes are kept).
    def from_oead_param(p):
        kind = str(p.type()).split(".")[1].lower()
        v = p.v
        if kind in ("vec2", "vec3", "vec4"):
            return kind, tuple(getattr(v, f) for f in ("xyzt" if kind == "vec4" else "xyz")[:int(kind[3])])
        if kind == "color":
            return kind, (v.r, v.g, v.b, v.a)
        if kind == "quat":
            return kind, (v.a, v.b, v.c, v.d)
        if kind.startswith("string"):
            return kind, str(v)
        if kind.startswith("curve"):
            return kind, [(c.a, c.b, list(c.floats)) for c in v]
        if kind in ("bufferint", "bufferu32", "bufferf32"):
            return kind, list(v)
        if kind == "bufferbinary":
            return kind, bytes(v)
        if kind == "bool":
            return kind, bool(v)
        return kind, (int(v) if kind in ("int", "u32") else v)

    def from_py_param(v):
        if isinstance(v, bool):
            return "bool", v
        if isinstance(v, float):
            return "f32", v
        if isinstance(v, pp.U32):
            return "u32", int(v)
        if isinstance(v, int):
            return "int", v
        for cls, kind, fields in ((pp.Vec2, "vec2", "xy"), (pp.Vec3, "vec3", "xyz"), (pp.Vec4, "vec4", "xyzw"),
                                  (pp.Color, "color", "rgba"), (pp.Quat, "quat", "abcd")):
            if isinstance(v, cls):
                return kind, tuple(getattr(v, f) for f in fields)
        for cls, kind in ((pp.String32, "string32"), (pp.String64, "string64"), (pp.String256, "string256")):
            if isinstance(v, cls):
                return kind, str(v)
        if isinstance(v, str):
            return "stringref", v
        if isinstance(v, pp.Curve):
            return f"curve{len(v.v) // 32}", [(v.v[i], v.v[i + 1], v.v[i + 2:i + 32]) for i in range(0, len(v.v), 32)]
        if isinstance(v, bytes):
            return "bufferbinary", v
        if isinstance(v, list) and v:
            return ("bufferu32" if isinstance(v[0], pp.U32) else "bufferint" if isinstance(v[0], int)
                    else "bufferf32"), list(v)
        raise ValueError(repr(v))

    def tree(lists, objects, param):
        # Keys are CRC-32 hashes, and names are not needed: the hashes are what was written.
        key = lambda k: getattr(k, "hash", k)
        return ({key(h): tree(l.lists, l.objects, param) for h, l in lists.items()},
                {key(h): {key(ph): param(pv) for ph, pv in o.params.items()} for h, o in objects.items()})

    def dump_hashed(t, depth=0):
        pad = "  " * depth
        lists, objects = t
        for h in sorted(lists):
            yield f"{pad}list {h}"
            yield from dump_hashed(lists[h], depth + 1)
        for h in sorted(objects):
            yield f"{pad}object {h}"
            for ph in sorted(objects[h]):
                kind, v = objects[h][ph]
                yield f"{pad}  param {ph} {kind} {payload(kind, v)}"

    def aamp(name, root, version=0, type_="xml", check_py=True):
        pio = A.ParameterIO()
        pio.version, pio.type = version, type_
        to_oead_list(root, pio)
        data = save(name, bytes(pio.to_binary()))
        want = "".join(l + "\n" for l in lines(root))
        read = A.ParameterIO.from_binary(data)
        assert (read.version, read.type) == (version, type_)
        got = tree(read.lists, read.objects, from_oead_param)
        assert "".join(l + "\n" for l in dump_hashed(got)) == want, name
        if check_py:
            py = aamp_py.Reader(data).parse()
            assert (py.version, py.type) == (version, type_)
            (_, root_list), = py.lists.items()
            got = tree(root_list.lists, root_list.objects, from_py_param)
            assert "".join(l + "\n" for l in dump_hashed(got)) == want, name
        save(name + ".dump", f"aamp {version} {type_.encode().hex()}\n{want}".encode())

    own = random.Random(4)

    def floats(n):
        return [f32(own.uniform(-1000, 1000)) for _ in range(n)]

    # oead 1.3.0 writes a file it cannot read (nor can aamp) when two buffers hold the same items, as the
    # second one then points past the end of the file: every buffer here is different, by `tag` or at random.
    def everything(tag):
        return {
            "Bool": ("bool", True), "BoolOff": ("bool", False),
            "F32": ("f32", f32(-1.5)), "Int": ("int", -2**31), "IntPos": ("int", 2**31 - 1),
            "Vec2": ("vec2", (f32(1), f32(-2.5))), "Vec3": ("vec3", (f32(1), f32(2), f32(3))),
            "Vec4": ("vec4", tuple(floats(4))), "Color": ("color", (f32(1), f32(0.5), f32(0), f32(1))),
            "Quat": ("quat", tuple(floats(4))),
            "String32": ("string32", "short"), "String32Full": ("string32", "y" * 31),
            "String64": ("string64", "s\u00e9" * 20), "String256": ("string256", "z" * 255),
            "Curve1": ("curve1", [(1, 2, floats(30))]), "Curve2": ("curve2", [(3, 4, floats(30)), (0, 0, floats(30))]),
            "Curve3": ("curve3", [(i, i + 1, floats(30)) for i in range(3)]),
            "Curve4": ("curve4", [(i, 2 * i, floats(30)) for i in range(4)]),
            "BufferInt": ("bufferint", [-1, 0, 5, 2**31 - 1, ord(tag[0])]), "BufferF32": ("bufferf32", floats(7)),
            "BufferU32": ("bufferu32", [0, 1, 2**32 - 1, ord(tag[0])]), "BufferBinary": ("bufferbinary", bytes(own.randrange(256) for _ in range(1001))),
            "U32": ("u32", 2**32 - 1), "StringRef": ("stringref", "a string reference " + tag),
            "StringRefLong": ("stringref", "w" * 4000), "StringRefEmpty": ("stringref", ""),
        }

    leaf = {"lists": {}, "objects": {"Leaf": {"Only": ("int", 1)}}}
    root = {
        "lists": {
            "Things": {"lists": {"Inner": {"lists": {"Deep": leaf}, "objects": {"Types": everything("deep")}}},
                       "objects": {"A": {"x": ("f32", f32(1)), "y": ("f32", f32(2))}, "B": {}}},
            "Empty": {"lists": {}, "objects": {}},
            "Many": {"lists": {f"list{i}": {"lists": {}, "objects": {f"o{i}": {"p": ("int", i)}}} for i in range(120)},
                     "objects": {}},
        },
        "objects": {"Types": everything("root"), "Count": {f"p{i}": ("int", i) for i in range(300)}},
    }
    aamp("types.aamp", root, 3, "xml")
    aamp("plain.aamp", {"lists": {}, "objects": {"Obj": {"P": ("bool", True)}}})
    aamp("empty.aamp", {"lists": {}, "objects": {}}, 0, "")
    aamp("typed.aamp", {"lists": {"L": leaf}, "objects": {}}, 0xFFFFFFFF, "a longer type name")
    # An empty buffer has no type in aamp's reader, and two of them are written as one (see above).
    for kind, empty in (("bufferint", []), ("bufferu32", []), ("bufferf32", []), ("bufferbinary", b"")):
        aamp(f"empty_{kind}.aamp", {"lists": {}, "objects": {"O": {"p": (kind, empty), "q": ("int", 1)}}}, check_py=False)


aamp_fixtures()
