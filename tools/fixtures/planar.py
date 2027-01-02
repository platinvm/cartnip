"""Bitplane tiles (Game Boy, NES, SNES, ...)."""

import pathlib
import random
import subprocess
import tempfile

from .common import fields, save


# One random indexed picture per depth, written as tile data by other programs, and their bytes
# kept once if they agree: RGBDS 1.0.5 `rgbgfx` (MIT, prebuilt release binary; RGBGFX names it),
# SuperFamiconv 0.12.0-beta4 (MIT, built with cargo from its tag; SUPERFAMICONV names it) and
# `pilbmp2nes.py` from github.com/pinobatch/nrom-template (tools/pilbmp2nes.py, last changed in
# commit 63fa9bc; PILBMP2NES names it, and it needs Pillow 13.0.0). planar.fields says which
# program wrote which: depth, layout, file, programs. Needs `pip install pillow==13.0.0`.
def planar_fixtures():
    import os, sys
    from PIL import Image

    rgbgfx = os.environ.get("RGBGFX", "rgbgfx")
    sfc = os.environ.get("SUPERFAMICONV", "superfamiconv")
    pil = os.environ["PILBMP2NES"]
    r = random.Random(31)
    lines = []
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)

        def run(*args):
            subprocess.run([str(a) for a in args], check=True, capture_output=True)

        for bpp in (1, 2, 4, 8):
            # 8 by 4 tiles, and every colour number is there.
            size = 64 * 32
            indices = bytes(r.randrange(1 << bpp) for _ in range(size))
            assert set(indices) == set(range(1 << bpp))
            save(f"planar{bpp}.idx", indices)
            indexed = Image.new("P", (64, 32))
            indexed.putdata(indices)
            indexed.putpalette([v for i in range(256) for v in (i, i, i)])
            indexed.save(tmp / "indexed.png")
            rgb = Image.new("RGB", (64, 32))
            rgb.putdata([(255 - 255 * i // ((1 << bpp) - 1),) * 3 for i in indices])
            rgb.save(tmp / "rgb.png")

            def pilmap(planes):
                run(sys.executable, "-I", pil, "-p", planes, tmp / "indexed.png", tmp / "pil.bin")
                return (tmp / "pil.bin").read_bytes()

            def sfcmode(mode, *extra):
                run(sfc, "tiles", "-i", tmp / "indexed.png", "-d", tmp / "sfc.bin", "-M", mode, "-R", "-D", "-F", *extra)
                return (tmp / "sfc.bin").read_bytes()

            def rgbgfxdepth(depth):
                colors = ",".join("#%02x%02x%02x" % ((255 - 255 * i // (2 ** depth - 1),) * 3) for i in range(2 ** depth))
                run(rgbgfx, "-d", depth, "-c", colors, "-o", tmp / "gfx.bin", tmp / "rgb.png")
                return (tmp / "gfx.bin").read_bytes()

            pairs = ";".join(",".join(str(p) for p in range(i, i + 2)) for i in range(0, bpp, 2)) if bpp > 1 else "0"
            written = {  # layout: [(program, bytes)]
                "Planes": [("pilbmp2nes", pilmap(";".join(str(p) for p in range(bpp))))],
                "Rows": [("pilbmp2nes", pilmap(",".join(str(p) for p in range(bpp))))],
                "Pairs": [("pilbmp2nes", pilmap(pairs))],
            }
            if bpp == 1:
                written["Rows"].append(("rgbgfx", rgbgfxdepth(1)))
            if bpp == 2:
                written["Rows"] += [("rgbgfx", rgbgfxdepth(2)), ("superfamiconv-gb", sfcmode("gb")),
                                    ("superfamiconv-snes", sfcmode("snes", "-B", "2"))]
                written["Pairs"].append(("superfamiconv-snes", sfcmode("snes", "-B", "2")))
            if bpp == 4:
                written["Pairs"].append(("superfamiconv-snes", sfcmode("snes", "-B", "4")))
                written["Rows"].append(("superfamiconv-sms", sfcmode("sms")))
            if bpp == 8:
                written["Pairs"].append(("superfamiconv-snes", sfcmode("snes", "-B", "8")))
            for layout, outputs in written.items():
                data = outputs[0][1]
                assert len(data) == bpp * 8 * 32
                assert all(o == data for _, o in outputs), (bpp, layout, [n for n, o in outputs if o != data])
                # Where two layouts coincide, the file is the same: keep both names.
                save(f"planar{bpp}.{layout.lower()}", data)
                lines.append((bpp, layout, f"planar{bpp}.{layout.lower()}", "+".join(n for n, _ in outputs)))
    fields("planar.fields", lines)


planar_fixtures()
