"""DS 3D texture pattern animations: NSBTP."""

from struct import pack

from .common import save
from ._g3d import g3d_dictionary, g3d_dump, g3d_file


# Our own code writes the files; what they mean is read by Nds4j (commit d6d1148), as in nsbca.py.
# Needs NDS4J_G3D (the class folder or jar of a build of it) and java/javac on PATH or in JAVA_HOME/bin.
def nsbtp_fixtures():
    def pattern_animation(frames, textures, palettes, materials):
        """materials: (name, [(frame, texture index, palette index)])."""
        count = len(materials)
        head = 12 + len(g3d_dictionary([(n, bytes(8)) for n, _ in materials]))
        keys, at = [], head
        for _, frames_of in materials:
            keys.append(b"".join(pack("<HBB", *k) for k in frames_of))
        entries, at = [], head
        for (name, frames_of), data in zip(materials, keys):
            entries.append((name, pack("<HHHH", len(frames_of), 0, len(frames_of) * 4096 // frames if frames else 0, at)))
            at += len(data)
        names = lambda items: b"".join(n.encode().ljust(16, b"\0") for n in items)
        tex_at = at
        plt_at = tex_at + 16 * len(textures)
        return (b"M\0PT" + pack("<HBBHH", frames, len(textures), len(palettes), tex_at, plt_at) + g3d_dictionary(entries)
                + b"".join(keys) + names(textures) + names(palettes))

    blink = pattern_animation(100, ["eye_open", "eye_half", "eye_shut"], ["day", "night"], [
        ("eyes", [(0, 0, 0), (10, 1, 0), (12, 2, 0), (40, 0, 1), (41, 1, 1), (99, 2, 1)]),
        ("mouth", [(5, 1, 1), (60, 2, 0)]),
        ("empty", []),
        ("once", [(0, 2, 1)]),
    ])
    short = pattern_animation(3, ["a"], ["b"], [("m", [(0, 0, 0), (2, 0, 0)])])
    files = {
        "pattern.nsbtp": g3d_file(b"BTP0", b"PAT0", [("blink", blink), ("short", short)]),
        "pattern_one.nsbtp": g3d_file(b"BTP0", b"PAT0", [("short", short)]),
    }
    for name, data in files.items():
        save(name, data)
    g3d_dump("nsbtp", files)


nsbtp_fixtures()
