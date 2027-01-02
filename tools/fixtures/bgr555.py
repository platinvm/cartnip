"""BGR555."""

from struct import pack

import ndspy.color

from .common import rng, save
from . import blz  # noqa: F401  (runs after it: they share the random generator, which must be used in this order)


# Random colours, bit 15 included (it is not part of the colour), and the edges. ndspy expands
# them to 8 bits per channel.
colors = [0, 0x1F, 0x3E0, 0x7C00, 0x7FFF, 0x8000, 0xFFFF] + [rng.randrange(0x10000) for _ in range(1000)]
save("colors.pal", b"".join(pack("<H", c) for c in colors))
save("colors.rgb", b"".join(bytes(ndspy.color.unpack255(c)[:3]) for c in colors))
