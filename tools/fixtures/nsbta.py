"""DS 3D texture animations: NSBTA."""

import random
from struct import pack

from .common import save
from ._g3d import g3d_count, g3d_dictionary, g3d_dump, g3d_file


# Our own code writes the files; what they mean is read by Nds4j (commit d6d1148), as in nsbca.py.
# Needs NDS4J_G3D (the class folder or jar of a build of it) and java/javac on PATH or in JAVA_HOME/bin.
def nsbta_fixtures():
    import math

    r = random.Random(12)
    fx32 = lambda v: pack("<i", round(v * 4096))
    fx16 = lambda v: pack("<h", round(v * 4096))

    def texture_animation(frames, materials):
        """materials: (name, five channels): scale s and t, rotation and translation s and t, each
        ("const", value, narrow), ("var", values, step, narrow), and for the rotation ("const",
        degrees) and ("var", degrees, step)."""
        def info(flags, step, frames):
            last = (frames - 1) // step * step if step > 1 else frames
            return flags | {1: 0, 2: 1, 4: 2}[step] << 30 | last

        def build(base, arrays):
            def array(data):
                arrays.append(data)
                return base + sum(len(a) for a in arrays[:-1])
            entries = []
            for name, channels in materials:
                words = b""
                for i, channel in enumerate(channels):
                    if i == 2:
                        pair = lambda d: pack("<hh", round(math.sin(math.radians(d)) * 4096), round(math.cos(math.radians(d)) * 4096))
                        if channel[0] == "const":
                            words += pack("<II", 1 << 29, int.from_bytes(pair(channel[1]), "little"))
                        else:
                            _, degrees, step = channel
                            words += pack("<II", info(0, step, frames), array(b"".join(pair(d) for d in degrees)))
                    elif channel[0] == "const":
                        _, value, narrow = channel
                        words += pack("<II", 1 << 29 | narrow << 28, int.from_bytes((fx16 if narrow else fx32)(value), "little"))
                    else:
                        _, values, step, narrow = channel
                        assert len(values) == g3d_count(frames, step)
                        words += pack("<II", info(narrow << 28, step, frames), array(b"".join((fx16 if narrow else fx32)(v) for v in values)))
                entries.append((name, words))
            return entries

        base = 8 + len(g3d_dictionary([(n, bytes(40)) for n, _ in materials]))
        arrays = []
        entries = build(base, arrays)
        data = b"".join(arrays)
        return b"M\0AT" + pack("<HBB", frames, 1, 0) + g3d_dictionary(entries) + data

    def values(frames, step, low=-2.0, high=2.0):
        return [round(r.uniform(low, high) * 4096) / 4096 for _ in range(g3d_count(frames, step))]

    angles = lambda frames, step: [round(r.uniform(-179, 179), 1) for _ in range(g3d_count(frames, step))]
    scroll = texture_animation(13, [
        ("water", [("var", values(13, 1, 0.5, 2), 1, True), ("var", values(13, 1), 1, False), ("var", angles(13, 1), 1),
                   ("var", values(13, 1), 1, True), ("const", -0.75, False)]),
        ("steps", [("const", 1.25, True), ("const", 3.0, False), ("var", angles(13, 2), 2),
                   ("var", values(13, 4), 4, False), ("var", values(13, 2), 2, True)]),
    ])
    spin = texture_animation(1, [("coin", [("const", 1.0, True), ("const", 1.0, True), ("const", 30.0), ("var", values(1, 1), 1, True), ("const", 0.0, True)])])
    still = texture_animation(0, [("rock", [("const", 2.0, False), ("const", 0.5, True), ("const", -90.0), ("const", 0.25, False), ("const", 0.0, False)])])
    files = {
        "texture.nsbta": g3d_file(b"BTA0", b"SRT0", [("scroll", scroll), ("spin", spin), ("still", still)]),
        "texture_one.nsbta": g3d_file(b"BTA0", b"SRT0", [("spin", spin)]),
    }
    for name, data in files.items():
        save(name, data)
    g3d_dump("nsbta", files)


nsbta_fixtures()
