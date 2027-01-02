"""DS graphics: NCLR, NCGR, NSCR."""

from struct import pack

import ndspy.color

from .common import OUT, save
from ._nitro import nitro
from .tiles import pal256
from . import nitro_narc  # noqa: F401  (runs after it: they share the random generator, which must be used in this order)


# Our own code writes the headers, because ndspy has no reader or writer for these files. What
# ndspy decides is the content: the colours (`unpack255`), the tile pixels (`loadImageTiles`, the
# `tiles*.indices` above) and the map entries (`TilemapTile`, the `map.fields` above).
def nclr(code, pal):
    data = b"".join(pack("<H", c) for c in pal)
    return nitro(b"RLCN", (b"TTLP", pack("<IIII", code, 0, len(data), 16) + data))


save("sprite4.nclr", nclr(3, pal256[:32]))  # two palettes of 16
save("sprite8.nclr", nclr(4, pal256))
save("sprite4.rgb", b"".join(bytes(ndspy.color.unpack255(c)[:3]) for c in pal256[:32]))
save("sprite8.rgb", b"".join(bytes(ndspy.color.unpack255(c)[:3]) for c in pal256))

for name, code, width in (("4", 3, 4), ("8", 4, 3)):
    raw = (OUT / f"tiles{name}.bin").read_bytes()
    head = pack("<HHIIIII", 12 // width, width, code, 0, 0, len(raw), 0x18)
    save(f"sprite{name}.ncgr", nitro(b"RGCN", (b"RAHC", head + raw)))

map_raw = (OUT / "map.bin").read_bytes()
save("sprite.nscr", nitro(b"RCSN", (b"NRCS", pack("<HHHHI", 256, 256, 0, 0, len(map_raw)) + map_raw)))
