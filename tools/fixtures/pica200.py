"""3DS textures: PICA200."""

import pathlib
import random
import tempfile
from struct import pack

from .common import save
from ._pica import PICA_FORMATS, etc1_blocks_3ds, load_graphx
from ._pk3ds import pk3ds_ref


# The texture formats of the 3DS GPU, 16x32 pixels of random bytes each (random bytes are valid for
# every format but ETC1, see below). Two independent implementations read them:
# - 3DSkit (Tyulis/3DSkit, GPLv3, Python): `py3DSkit/graphx.py` is loaded from a checkout
#   (DSKIT_DIR, never committed) and writes `pica200_<format>.3dskit`, RGBA bytes. It is wrong for
#   RGBA8 (it reads the bytes as R, G, B, A, the 3DS stores A, B, G, R) and for A4 (it has the
#   same number as L4), so those two are not written.
# - pk3DS's BCLIM code (see GARC below), through `Pk3dsRef bclim-dump` on the same bytes in a BCLIM
#   wrapper: `pica200_<format>.pk3ds`, rows of RGBA in hex. It has no ETC1. It keeps 4-bit
#   channels as they are (0 to 15), gives HILO8 a blue of 255, and turns 6-bit green into 0 to 252.
# Needs DSKIT_DIR and PK3DS_CTR.
def pica200_fixtures():
    import numpy as np

    graphx = load_graphx()
    r = random.Random(21)
    w, h = 16, 32
    pk3ds_in = {}
    with tempfile.TemporaryDirectory() as tmp:
        for gpu, name, dskit, bclim, bits in PICA_FORMATS:
            size = w * h * bits // 8
            if name == "etc1":
                data = etc1_blocks_3ds(r, size // 8)
            elif name == "etc1a4":
                data = b"".join(bytes(r.randrange(256) for _ in range(8)) + etc1_blocks_3ds(r, 1) for _ in range(size // 16))
            else:
                data = bytes(r.randrange(256) for _ in range(size))
            assert len(data) == size
            save(f"pica200_{name}.bin", data)
            if dskit:
                out = np.zeros(w * h * 4, dtype=np.uint8)
                graphx.extractTiledTexture(np.frombuffer(data, dtype=np.uint8), out, w, h, getattr(graphx, dskit), -1, True)
                save(f"pica200_{name}.3dskit", out.tobytes())
            # pk3DS reads a 4-byte word for each 3-byte RGB8 pixel, so it always fails on the last one.
            if name not in ("etc1", "etc1a4", "rgb8"):
                footer = b"CLIM" + pack("<HHIIHH", 0xFEFF, 0x14, 0x02020000, len(data) + 0x28, 1, 0)
                footer += pack("<4sIHHBBHI", b"imag", 0x10, w, h, bclim, 0, 0, len(data))
                (pathlib.Path(tmp) / f"{name}.bclim").write_bytes(data + footer)
                pk3ds_in[name] = pathlib.Path(tmp) / f"{name}.bclim"
        dump = pk3ds_ref("bclim-dump", *pk3ds_in.values())
        assert "error" not in dump, [l for l in dump.split("\n") if l.startswith("==") or l == "error"]
        for name in pk3ds_in:
            part = dump.split(f"== {name}.bclim\n", 1)[1].split("\n== ", 1)[0].rstrip("\n")
            header, rows = part.split("\n", 1)
            assert header.startswith(f"bclim valid 1 width {w} height {h} format "), header
            save(f"pica200_{name}.pk3ds", (rows + "\n").encode())


pica200_fixtures()
