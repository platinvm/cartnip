"""Backwards LZ."""

from .common import OUT, rng, save
from . import rle  # noqa: F401  (runs after it: they share the random generator, which must be used in this order)


import ndspy.codeCompression
from pyctr.type.exefs import decompress_code


def blz(name, data, prefix=b""):
    """Compresses with ndspy and checks that ndspy and pyctr read it back."""
    packed = prefix + ndspy.codeCompression.compress(data)
    save(name + ".blz", packed)
    if packed[-4:] == bytes(4):
        # Stored as it is, footer included: that is what ndspy returns. pyctr has no such case.
        assert ndspy.codeCompression.decompress(packed) == packed
    else:
        assert ndspy.codeCompression.decompress(packed) == prefix + data
        assert decompress_code(packed) == prefix + data  # pyctr, for 3DS .code


blz("plain", (OUT / "plain.bin").read_bytes())
blz("far", (OUT / "far.bin").read_bytes())
blz("zeros", bytes(5000))
# Part of the file is not compressed: ndspy leaves the beginning as it is.
blz("prefix", (OUT / "plain.bin").read_bytes(), bytes(rng.randrange(256) for _ in range(100)))
# Data that does not compress: ndspy writes it with a footer that says so.
blz("noise", (OUT / "noise.bin").read_bytes())
