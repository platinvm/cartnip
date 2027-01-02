"""Huffman."""

from struct import pack

from .common import rng, save
from . import lz11  # noqa: F401  (runs after it: they share the random generator, which must be used in this order)


def huffman(data, bits):
    """No Python package writes this, so this is an encoder of our own, separate from the Rust
    decoder. The reader that agrees with it is the one in mGBA, see the pull request."""
    syms = list(data) if bits == 8 else [n for b in data for n in (b & 15, b >> 4)]
    heap = sorted((syms.count(s), i, s) for i, s in enumerate(sorted(set(syms))))
    uid = 1000
    while len(heap) > 1:
        a, b = heap.pop(0), heap.pop(0)
        uid += 1
        heap.append((a[0] + b[0], uid, (a[2], b[2])))
        heap.sort()
    # Breadth first keeps child offsets within 6 bits for small alphabets.
    table, codes, queue = [0, None], {}, [(1, heap[0][2], "")]
    while queue:
        at, node, code = queue.pop(0)
        pair = len(table)
        table += [None, None]
        flags = 0
        for bit, child in enumerate(node):
            if isinstance(child, tuple):
                queue.append((pair + bit, child, code + str(bit)))
            else:
                flags |= 0x80 >> bit
                table[pair + bit] = child
                codes[child] = code + str(bit)
        offset = (pair - (at & ~1)) // 2 - 1
        assert offset < 64
        table[at] = flags | offset
    while len(table) % 4:
        table.append(0)
    table[0] = len(table) // 2 - 1
    stream = "".join(codes[s] for s in syms)
    stream += "0" * (-len(stream) % 32)
    body = b"".join(pack("<I", int(stream[i : i + 32], 2)) for i in range(0, len(stream), 32))
    return pack("<I", 0x20 | bits | len(data) << 8) + bytes(table) + body


small = save("small.bin", bytes(rng.choice(b"aaaaabbbcdefghij") for _ in range(3000)))
save("small.huff8", huffman(small, 8))
save("small.huff4", huffman(small, 4))
