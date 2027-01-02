"""The texture formats of the 3DS GPU, shared by the PICA200 and BCLIM fixtures. Needs DSKIT_DIR."""

import pathlib


PICA_FORMATS = [  # GPU number, name, 3DSkit name, BCLIM number, bits per pixel
    (0, "rgba8", None, 9, 32), (1, "rgb8", "RGB8", 6, 24), (2, "rgba5551", "RGBA5551", 7, 16),
    (3, "rgb565", "RGB565", 5, 16), (4, "rgba4", "RGBA4", 8, 16), (5, "la8", "LA8", 3, 16),
    (6, "hilo8", "RG8", 4, 16), (7, "l8", "L8", 0, 8), (8, "a8", "A8", 1, 8), (9, "la4", "LA4", 2, 8),
    (10, "l4", "L4", 12, 4), (11, "a4", None, 13, 4), (12, "etc1", "ETC1", 10, 4), (13, "etc1a4", "ETC1A4", 11, 8),
]


def etc1_blocks_3ds(r, count):
    """Random ETC1 blocks in 3DS byte order. Differential blocks whose second colour would leave the
    5-bit range are changed (that is undefined, and the implementations disagree about it)."""
    out = b""
    for _ in range(count):
        bits = r.getrandbits(64)
        if bits >> 33 & 1:
            for top in (60, 52, 44):
                first = bits >> (top - 1) & 31
                delta = (bits >> (top - 4) & 7 ^ 4) - 4
                if not 0 <= first + delta <= 31:
                    bits &= ~(7 << (top - 4))
        out += bits.to_bytes(8, "little")
    return out


def load_graphx():
    """3DSkit's graphx.py, from DSKIT_DIR."""
    import os, sys

    # NumPy 2 refuses `uint8 + negative number`, which its ETC1 code does: the two colour arrays
    # are made wider, and nothing else is changed.
    code = (pathlib.Path(os.environ["DSKIT_DIR"]) / "py3DSkit" / "graphx.py").read_text()
    for name in ("color1", "color2"):
        assert f"{name} = np.zeros(3, dtype=np.uint8)" in code
        code = code.replace(f"{name} = np.zeros(3, dtype=np.uint8)", f"{name} = np.zeros(3, dtype=np.int32)")
    graphx = type(sys)("graphx")
    exec(compile(code, "graphx.py", "exec"), graphx.__dict__)
    return graphx
