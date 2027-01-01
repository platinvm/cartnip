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


# --- LZ11 --------------------------------------------------------------------------------------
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
