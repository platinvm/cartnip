"""Writes testdata. Everything in it is synthetic: no game data is involved.

An independent implementation writes each file, or has to read back what this script wrote, so the
Rust tests do not just agree with themselves.

    pip install ndspy==4.2.0 nlzss11==1.10
"""
import pathlib, random

import ndspy.lz10

OUT = pathlib.Path(__file__).parent.parent / "testdata"
OUT.mkdir(parents=True, exist_ok=True)
rng = random.Random(1)


def save(name, data):
    (OUT / name).write_bytes(data)
    return bytes(data)


# --- LZ10 --------------------------------------------------------------------------------------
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
