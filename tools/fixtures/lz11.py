"""LZ11."""

from .common import OUT, rng, save
from . import lz10  # noqa: F401  (runs after it: they share the random generator, which must be used in this order)


import nlzss11


def lz11_stream(tokens, size, extended=False):
    """Writes LZ11 by hand: ("lit", byte) and ("copy", length, distance) tokens. Returns the block
    and the output it describes. nlzss11 only ever writes matches of up to 3 bytes of header, so this
    is the only way to get all three forms."""
    out, body = bytearray(), bytearray()
    for start in range(0, len(tokens), 8):
        group = tokens[start:start + 8]
        flags, chunk = 0, bytearray()
        for i, t in enumerate(group):
            if t[0] == "lit":
                chunk.append(t[1])
                out.append(t[1])
                continue
            flags |= 0x80 >> i
            _, n, d = t
            assert 3 <= n <= 0x10110 and 1 <= d <= 4096 and d <= len(out)
            if n <= 0x10:
                chunk += bytes([(n - 1) << 4 | (d - 1) >> 8, (d - 1) & 255])
            elif n <= 0x110:
                n -= 0x11
                chunk += bytes([n >> 4, (n & 15) << 4 | (d - 1) >> 8, (d - 1) & 255])
            else:
                n -= 0x111
                chunk += bytes([0x10 | n >> 12, n >> 4 & 255, (n & 15) << 4 | (d - 1) >> 8, (d - 1) & 255])
            for _ in range(t[1]):
                out.append(out[-d])
        body.append(flags)
        body += chunk
    assert len(out) == size
    head = bytes([0x11]) + (b"\0\0\0" + size.to_bytes(4, "little") if extended else size.to_bytes(3, "little"))
    block = bytes(head + body)
    assert bytes(nlzss11.decompress(block)) == bytes(out)  # the independent reader agrees
    return block, bytes(out)


# Every form at its smallest and largest length (the longest match is in long.lz11), distances 1 to 4096.
tokens = [("lit", rng.randrange(256)) for _ in range(4096)]
for n, d in [(3, 1), (16, 4096), (0x11, 5), (0x110, 4096), (0x111, 1), (0x111, 4096),
             (0x112, 17), (0x800, 4000), (5, 2), (0x10, 3)]:
    tokens.append(("copy", n, d))
for _ in range(60):
    n = rng.choice([3, 4, 16, 17, 100, 0x110, 0x111, 500])
    tokens.append(("copy", n, rng.randrange(1, 4097)))
    tokens.extend(("lit", rng.randrange(256)) for _ in range(rng.randrange(3)))
size = sum(1 if t[0] == "lit" else t[1] for t in tokens)
block, data = lz11_stream(tokens, size)
save("forms.lz11", block)
save("forms.bin", data)

# 16 MiB and one byte of the same letter, with the extended size, in under 1 KiB.
total = 0x100_0001
tokens, left = [("lit", ord("a"))], total - 1
while left:
    n = min(left, 0x10110)
    if left - n and left - n < 3:
        n -= 3
    tokens.append(("copy", n, 1))
    left -= n
block, data = lz11_stream(tokens, total, extended=True)
assert data == b"a" * total
save("long.lz11", block)

# What nlzss11 itself writes: text-like data, and data that does not compress.
plain = (OUT / "plain.bin").read_bytes()
for name, data in [("plain", plain), ("noise", (OUT / "noise.bin").read_bytes())]:
    packed = save(name + ".lz11", bytes(nlzss11.compress(data)))
    assert packed[0] == 0x11 and bytes(nlzss11.decompress(packed)) == data

assert bytes(nlzss11.compress(bytes(0xFF_FFFF)))[:6].hex() == "11ffffff3f00"
assert bytes(nlzss11.compress(bytes(0x100_0000)))[:9].hex() == "11000000000000013f"
assert bytes(nlzss11.compress(bytes(0x100_0001)))[:9].hex() == "11000000010000013f"
