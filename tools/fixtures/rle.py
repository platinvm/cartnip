"""RLE."""

from struct import pack

from .common import OUT, rng, save
from . import huffman  # noqa: F401  (runs after it: they share the random generator, which must be used in this order)


def rle(tokens):
    """("lit", bytes) of 1 to 128 bytes and ("run", n, byte) with n from 3 to 130. No Python package
    writes this, so this is a writer of our own; mGBA's BIOS decoder is the independent reader."""
    out, body = bytearray(), bytearray()
    for t in tokens:
        if t[0] == "lit":
            assert 1 <= len(t[1]) <= 128
            body += bytes([len(t[1]) - 1]) + t[1]
            out += t[1]
        else:
            assert 3 <= t[1] <= 130
            body += bytes([0x80 | t[1] - 3, t[2]])
            out += bytes([t[2]]) * t[1]
    return pack("<I", 0x30 | len(out) << 8) + bytes(body), bytes(out)


def rle_greedy(data):
    tokens, lit, i = [], bytearray(), 0
    while i < len(data):
        n = 1
        while i + n < len(data) and data[i + n] == data[i] and n < 130:
            n += 1
        if n >= 3:
            for _ in range(0, len(lit), 128):
                tokens.append(("lit", bytes(lit[:128])))
                lit = lit[128:]
            tokens.append(("run", n, data[i]))
            i += n
        else:
            lit.append(data[i])
            i += 1
    while lit:
        tokens.append(("lit", bytes(lit[:128])))
        lit = lit[128:]
    return tokens


for name in ["plain", "noise"]:
    data = (OUT / (name + ".bin")).read_bytes()
    block, back = rle(rle_greedy(data))
    assert back == data
    save(name + ".rle", block)

# Every length of run (3 to 130) and of literals (1 to 128), one after the other.
tokens = []
for n in range(3, 131):
    tokens.append(("run", n, rng.randrange(256)))
    tokens.append(("lit", bytes(rng.randrange(256) for _ in range(131 - n))))
block, data = rle(tokens)
save("runs.rle", block)
save("runs.bin", data)
