"""DS 3D material colour animations: NSBMA."""

import random
from struct import pack

from .common import save
from ._g3d import g3d_dictionary, g3d_dump, g3d_file


# Our own code writes the files; what they mean is read by Nds4j (commit d6d1148), as in nsbca.py.
# Needs NDS4J_G3D (the class folder or jar of a build of it) and java/javac on PATH or in JAVA_HOME/bin.
def nsbma_fixtures():
    r = random.Random(13)

    def color_animation(frames, materials):
        """materials: (name, five channels): diffuse, ambient, specular and emission, then alpha;
        each ("const", value) or ("var", values), with a value for every frame. Returns the
        animation, and the text that a reader of it should give."""
        head = 8 + len(g3d_dictionary([(n, bytes(20)) for n, _ in materials]))
        data, entries, text = b"", [], ""
        for name, channels in materials:
            words = b""
            text += f"material {name}\n"
            for i, (kind, value) in enumerate(channels):
                tag = ["diffuse", "ambient", "specular", "emission", "alpha"][i]
                text += f"{tag} constant {value}\n" if kind == "const" else f"{tag} frames {' '.join(map(str, value))}\n"
                if kind == "const":
                    words += pack("<I", 1 << 29 | frames << 16 | value)
                else:
                    assert len(value) == frames
                    words += pack("<I", frames << 16 | head + len(data))
                    data += b"".join(pack("<H" if i < 4 else "<B", v) for v in value)
                    data += bytes(len(data) % 2)
            entries.append((name, words))
        return b"M\0AM" + pack("<HH", frames, 1) + g3d_dictionary(entries) + data, text

    color = lambda: r.randrange(1 << 15)
    colors = lambda n: [color() for _ in range(n)]
    alphas = lambda n: [r.randrange(32) for _ in range(n)]
    glow, _ = color_animation(9, [
        ("lamp", [("var", colors(9)), ("const", color()), ("const", 0), ("var", colors(9)), ("var", alphas(9))]),
        ("shade", [("const", 0x7FFF), ("const", 0), ("var", colors(9)), ("const", color()), ("const", 31)]),
    ])
    # More frames than 8 bits can count.
    long, long_text = color_animation(300, [("eye", [("var", colors(300)), ("const", color()), ("const", color()), ("const", color()), ("var", alphas(300))])])
    one, _ = color_animation(1, [("flash", [("var", colors(1)), ("var", colors(1)), ("const", 1), ("const", 2), ("var", alphas(1))])])
    files = {
        "colors.nsbma": g3d_file(b"BMA0", b"MAT0", [("glow", glow), ("one", one)]),
        "colors_long.nsbma": g3d_file(b"BMA0", b"MAT0", [("long", long)]),
    }
    for name, data in files.items():
        save(name, data)
    g3d_dump("nsbma", files)
    # Nds4j counts the frames of a channel in 8 bits, so it cannot read the long file, and what it
    # wrote for it is only right for the first 44 frames. This is what the script put in.
    save("colors_long.nsbma.values", ("animation long frames 300\n" + long_text).encode())


nsbma_fixtures()
