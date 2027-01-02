"""LZ10."""

import ndspy.lz10

from .common import rng, save


def lz10(name, data):
    save(name + ".bin", data)
    packed = save(name + ".lz10", ndspy.lz10.compress(data))
    assert ndspy.lz10.decompress(packed) == data


# Repeated words give matches at many distances, and the long run gives overlapping ones.
words = [bytes(rng.randrange(256) for _ in range(rng.randrange(1, 9))) for _ in range(40)]
lz10("plain", b"".join(rng.choice(words) for _ in range(1500)) + b"\7" * 5000 + b"end")
# Nothing to match: all literals.
lz10("noise", bytes(rng.randrange(256) for _ in range(300)))
# A match at the largest distance, 4096.
far = bytes(rng.randrange(256) for _ in range(4096))
lz10("far", far + far + b"x")


# The headers quoted in cartnip-cx-common's tests.
assert ndspy.lz10.compress(bytes(1))[:6].hex() == "100100000000"
assert ndspy.lz10.compress(bytes(0xFF_FFFF))[:6].hex() == "10ffffff1f00"
