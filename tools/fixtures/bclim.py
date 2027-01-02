"""3DS images: BCLIM."""

import pathlib
import random
from struct import pack

from .common import OUT, save
from ._pica import PICA_FORMATS, etc1_blocks_3ds, load_graphx
from ._pk3ds import pk3ds_ref


# BCLIM files written by our own code (no tool writes them on Linux), one of each format at two
# sizes that are not powers of two, with random pixels. What they mean is read by the same two
# implementations as for PICA200 above: pk3DS's BCLIM class (`*.pk3ds`, rows of RGBA in hex, cropped
# to the image size; not for ETC1 and RGB8) and 3DSkit (`*.3dskit`, RGBA bytes, cropped; not for
# RGBA8 and A4). The palette variant of Pokemon X and Y is written too, and read by pk3DS, which
# decodes its colours as RGB565 (ours are RGBA5551, as in the real files), so the test compares the
# two through the palette; pk3DS cannot read a palette of exactly 16 colours, so there is none.
# Needs DSKIT_DIR and PK3DS_CTR.
def clim(data, width, height, fmt, orientation=0, prefix=b""):
    foot = b"CLIM" + pack("<HHIIHH", 0xFEFF, 0x14, 0x02020000, len(prefix) + len(data) + 0x28, 1, 0)
    foot += pack("<4sIHHBBHI", b"imag", 0x10, width, height, fmt, orientation, 0, len(data))
    return prefix + data + foot


def bclim_fixtures():
    import numpy as np

    graphx = load_graphx()
    r = random.Random(23)
    pad = lambda n: max(8, 1 << (n - 1).bit_length())
    files = {}
    for w, h in [(20, 12), (12, 20)]:
        for gpu, name, dskit, bclim, bits in PICA_FORMATS:
            size = pad(w) * pad(h) * bits // 8
            if name == "etc1":
                data = etc1_blocks_3ds(r, size // 8)
            elif name == "etc1a4":
                data = b"".join(bytes(r.randrange(256) for _ in range(8)) + etc1_blocks_3ds(r, 1) for _ in range(size // 16))
            else:
                data = bytes(r.randrange(256) for _ in range(size))
            key = f"bclim_{name}_{w}x{h}"
            files[key] = clim(data, w, h, bclim)
            if dskit:
                out = np.zeros(pad(w) * pad(h) * 4, dtype=np.uint8)
                graphx.extractTiledTexture(np.frombuffer(data, dtype=np.uint8), out, pad(w), pad(h), getattr(graphx, dskit), -1, True)
                save(key + ".3dskit", out.reshape(pad(h), pad(w), 4)[:h, :w].tobytes())

    def palette(count, w, h):
        """What Pokemon X and Y store: 2, the count, the colours, then square tiles of indices."""
        base = max(pad(w), pad(h))
        colors = [r.randrange(1 << 16) | 1 for _ in range(count)]
        colors[0] = 0xFFFE
        indices = [r.randrange(count) for _ in range(base * base)]
        half = count <= 16
        stream = bytearray()
        for tile in range(base * base // 64):
            tx, ty = tile % (base // 8), tile // (base // 8)
            for i in range(64):
                x = (i & 1) | (i >> 1 & 2) | (i >> 2 & 4)
                y = (i >> 1 & 1) | (i >> 2 & 2) | (i >> 3 & 4)
                stream.append(indices[(ty * 8 + y) * base + tx * 8 + x])
        if half:
            stream = bytearray(a | b << 4 for a, b in zip(stream[::2], stream[1::2]))
        data = pack("<HH", 2, count) + b"".join(pack("<H", c) for c in colors) + bytes(stream)
        return data + bytes(-len(data) % 16)

    for count in (3, 15, 16, 17, 40):
        files[f"bclim_palette{count}"] = clim(palette(count, 40, 30), 40, 30, 7)
    for key, data in files.items():
        save(key + ".bclim", data)
    reads = {k: pathlib.Path(OUT / (k + ".bclim")) for k in files if not any(t in k for t in ("_etc1", "_rgb8_", "palette16"))}
    dump = pk3ds_ref("bclim-dump", *reads.values())
    assert "error" not in dump, [l for l in dump.split("\n") if l.startswith("==") or l == "error"]
    for key in reads:
        part = dump.split(f"== {key}.bclim\n", 1)[1].split("\n== ", 1)[0].rstrip("\n")
        header, rows = part.split("\n", 1)
        assert header.startswith("bclim valid 1 "), header
        save(key + ".pk3ds", (rows + "\n").encode())


bclim_fixtures()
