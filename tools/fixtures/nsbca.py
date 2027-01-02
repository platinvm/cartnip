"""DS 3D joint animations: NSBCA."""

import random
from struct import pack

from .common import OUT, save
from ._g3d import g3d_count, g3d_dictionary, g3d_dump, g3d_file


# Our own code writes each file, because ndspy has no reader or writer for them. What they mean is
# read by Nds4j (GPL, Java, github.com/turtleisaac/Nds4j at commit d6d1148, built with javac from
# src/main/java; NDS4J_G3D is the class folder or jar): `DumpAnim` writes `*.dump`, the values that
# Nds4j reads at every frame (see tools/DumpAnim.java), and the Rust tests compare them.
def nsbca_fixtures():
    r = random.Random(11)
    fx32 = lambda v: pack("<i", round(v * 4096))
    fx16 = lambda v: pack("<h", round(v * 4096))

    def joint_animation(frames, tracks, pivots, bases):
        """tracks: (node, parts), parts is "identity", or a (T, R, S) of "identity", "bind" or a
        list of curves: ("const", value), ("var", values, step, narrow) and, for R, ("rconst",
        index), ("rvar", indices, step)."""
        nt = len(tracks)
        def build(base, arrays):
            def array(data):
                arrays.append(data)
                return base + sum(len(a) for a in arrays[:-1])
            out = []
            for node, parts in tracks:
                if parts == "identity":
                    out.append(pack("<HBB", 1, 0, node))
                    continue
                flags, body = 0, b""
                for bit, part, kind in ((1, parts[0], "t"), (6, parts[1], "r"), (9, parts[2], "s")):
                    if part == "identity":
                        flags |= 1 << bit
                    elif part == "bind":
                        flags |= 2 << bit
                    elif kind == "r":
                        head = part[0]
                        if head == "rconst":
                            flags |= 1 << 8
                            body += pack("<HH", part[1], 0)
                        else:
                            _, values, step = part
                            body += pack("<II", {1: 0, 2: 1, 4: 2}[step] << 30 | frames, array(pack(f"<{len(values)}H", *values)))
                    else:
                        for i, curve in enumerate(part):
                            if curve[0] == "const":
                                flags |= 1 << (bit + 2 + i)
                                body += fx32(curve[1]) + (fx32(1 / curve[1] if curve[1] else 0) if kind == "s" else b"")
                            else:
                                _, values, step, narrow = curve
                                assert len(values) == g3d_count(frames, step)
                                one = fx16 if narrow else fx32
                                data = b"".join(one(v) + (one(1 / v if v else 0) if kind == "s" else b"") for v in values)
                                info = {1: 0, 2: 1, 4: 2}[step] << 30 | narrow << 29 | frames << 16
                                body += pack("<II", info, array(data))
                out.append(pack("<HBB", flags, 0, node) + body)
            return out
        sizes = sum(map(len, build(0, [])))
        base = 0x14 + 2 * nt + sizes
        arrays = []
        built = build(base, arrays)
        heads, at = b"", 0x14 + 2 * nt
        for track in built:
            heads += pack("<H", at)
            at += len(track)
        data = b"".join(arrays)
        data += bytes(-len(data) % 4)
        pivot_at = 0x14 + 2 * nt + sizes + len(data)
        pool = b"".join(pack("<Hhh", p[0], round(p[1] * 4096), round(p[2] * 4096)) for p in pivots)
        pool += bytes(-len(pool) % 4)
        bases_at = pivot_at + len(pool)
        return (b"J\0AC" + pack("<HHIII", frames, nt, 1, pivot_at, bases_at) + heads + b"".join(built) + data + pool
                + b"".join(pack("<5H", *b) for b in bases))

    def values(frames, step, low=-4.0, high=4.0):
        return [round(r.uniform(low, high) * 4096) / 4096 for _ in range(g3d_count(frames, step))]

    pivots = [(0 | 0 << 4, 0.6, 0.8), (4 | 1 << 4 | 1 << 5, -0.25, 0.5), (8 | 1 << 6, 0.0, -1.0 + 1 / 4096)]
    bases = [tuple(r.randrange(1 << 16) for _ in range(5)) for _ in range(4)]
    rot = lambda n, step, frames: [(r.randrange(len(pivots)) | 0x8000 if r.random() < 0.5 else r.randrange(len(bases))) for _ in range(g3d_count(frames, step))]
    walk = joint_animation(11, [
        (0, ((("var", values(11, 1), 1, False), ("const", 1.5), ("var", values(11, 2, -7, 7), 2, True)),
             ("rvar", rot(0, 4, 11), 4),
             (("const", 2.0), ("var", values(11, 2, 0.5, 3), 2, False), ("var", values(11, 4, 0.5, 3), 4, True)))),
        (1, "identity"),
        (2, ("identity", ("rconst", 0x8001), "bind")),
        (7, ("bind", "identity", (("const", -1.0), ("const", 0.5), ("var", values(11, 1, 0.5, 2), 1, False)))),
        (3, ((("var", values(11, 4), 4, False), ("var", values(11, 4), 4, False), ("const", 0.0)), ("rconst", 2), "identity")),
    ], pivots, bases)
    # Steps of 4 with nothing after the last multiple, and one frame, and none.
    exact = joint_animation(9, [(0, ((("var", values(9, 4), 4, False), ("const", 0), ("const", 0)), ("rvar", rot(0, 4, 9), 4), "bind"))], pivots, bases)
    one = joint_animation(1, [(0, ((("var", values(1, 1), 1, True), ("const", 3), ("const", 0)), ("rconst", 0), "identity"))], pivots, bases)
    none = joint_animation(0, [(0, ("bind", "identity", "bind")), (1, "identity")], [], [])
    files = {
        "joints.nsbca": g3d_file(b"BCA0", b"JNT0", [("walk", walk), ("exact", exact), ("one", one), ("none", none)]),
        "joints_two.nsbca": g3d_file(b"BCA0", b"JNT0", [("idle", one)]),
    }
    for name, data in files.items():
        save(name, data)
    g3d_dump("nsbca", files)


nsbca_fixtures()
