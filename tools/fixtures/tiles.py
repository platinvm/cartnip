"""Tiles."""

from struct import pack

import ndspy.color
import ndspy.graphics2D as g2

from .common import rng, save
from . import bgr555  # noqa: F401  (runs after it: they share the random generator, which must be used in this order)


# 12 random tiles at each depth, and what ndspy makes of them: the indices, and the image of 4 (or 3)
# tiles per row in RGBA, where index 0 is transparent. The palette is 256 random colours.
pal256 = [rng.randrange(0x8000) for _ in range(256)]
rgb256 = [tuple(ndspy.color.unpack(c))[:3] for c in pal256]
save("palette256.pal", b"".join(pack("<H", c) for c in pal256))
for name, fmt, size, width in (("tiles4", g2.ImageFormat.I4, 32, 4), ("tiles8", g2.ImageFormat.I8, 64, 3)):
    raw = save(name + ".bin", bytes(rng.randrange(256) for _ in range(size * 12)))
    parsed = g2.loadImageTiles(raw, fmt)
    save(name + ".indices", bytes(p for t in parsed for p in t.pixels))
    colors = [(r, g, b, 1) for r, g, b in rgb256]
    image = g2.renderImageTiles(parsed, colors, 0, width)
    save(name + ".rgba", b"".join(bytes(ndspy.color.convert(c, ndspy.color.ColorFormat.TUPLE_RGB5A1, ndspy.color.ColorFormat.TUPLE_RGBA255)) for c in image))

# Map entries with every combination of flips and palettes. Tile 0 holds the indices 0 to 63, so what
# ndspy does to it shows where each pixel went. Each entry: tile, flip x, flip y, palette.
entries = [rng.randrange(0x10000) for _ in range(128)]
save("map.bin", b"".join(pack("<H", e) for e in entries))
fields, flipped = b"", b""
ramp = g2.loadImageTiles(bytes(range(64)), g2.ImageFormat.I8)
identity = [(i % 256, 0, 0, 1) for i in range(4096)]  # r5 is not wide enough, ndspy does not check
for e in entries:
    t = g2.TilemapTile(e)
    fields += pack("<HBBB", t.tileNum, t.hFlip, t.vFlip, t.paletteNum)
    flipped += bytes(px[0] for px in t.renderSingle(ramp[0], identity))
save("map.fields", fields)
save("map.flipped", flipped)
