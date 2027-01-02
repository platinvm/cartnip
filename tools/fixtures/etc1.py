"""ETC1."""

import random

from .common import save


import texture2ddecoder

# 1024 random blocks in the standard byte order. Random bits cover both modes, every table, both
# flips and the differential sums that leave the 5-bit range. texture2ddecoder decodes them one
# block wide, so each block is 4 columns of the image.
etc1_rng = random.Random(3)
etc1_blocks = save("etc1.blocks", bytes(etc1_rng.randrange(256) for _ in range(8 * 1024)))
bgra = texture2ddecoder.decode_etc1(etc1_blocks, 4 * 1024, 4)
rgb = bytearray()
for block in range(1024):
    for y in range(4):
        for x in range(4):
            i = (y * 4 * 1024 + block * 4 + x) * 4
            rgb += bytes((bgra[i + 2], bgra[i + 1], bgra[i]))
save("etc1.rgb", rgb)
