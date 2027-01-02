"""DS 3D visibility animations: NSBVA."""

import random
from struct import pack

from .common import save
from ._g3d import g3d_dump, g3d_file


# Our own code writes the files; what they mean is read by Nds4j (commit d6d1148), as in nsbca.py.
# Needs NDS4J_G3D (the class folder or jar of a build of it) and java/javac on PATH or in JAVA_HOME/bin.
def nsbva_fixtures():
    r = random.Random(17)

    def visibility_animation(frames, nodes):
        """One bit for each node of each frame, frame by frame, in whole 32-bit words."""
        bits = [r.randrange(2) for _ in range(frames * nodes)]
        bits += [0] * (-len(bits) % 32)
        data = b"".join(pack("<I", sum(b << i for i, b in enumerate(bits[w:w + 32]))) for w in range(0, len(bits), 32))
        return b"V\0AV" + pack("<HHHH", frames, nodes, 12 + len(data), 0) + data

    files = {
        # 35 bits: a last word that is not full; 32 bits: one that is.
        "visibility.nsbva": g3d_file(b"BVA0", b"VIS0", [("eyes", visibility_animation(7, 5)), ("full", visibility_animation(8, 4))]),
        "visibility_one.nsbva": g3d_file(b"BVA0", b"VIS0", [("one", visibility_animation(1, 1)), ("wide", visibility_animation(40, 37))]),
    }
    for name, data in files.items():
        save(name, data)
    g3d_dump("nsbva", files)


nsbva_fixtures()
