"""What every fixture module shares: where the files go, the random generator, and two small helpers."""
import pathlib
import random

TOOLS = pathlib.Path(__file__).parent.parent
OUT = TOOLS.parent / "testdata"
OUT.mkdir(parents=True, exist_ok=True)
# Used by the first modules only (lz10 to gba), in this order: what they write depends on it.
rng = random.Random(1)


def save(name, data):
    (OUT / name).write_bytes(data)
    return bytes(data)


pad = lambda data, n: bytes(data) + bytes(-len(data) % n)


def fields(name, lines):
    save(name, "".join(" ".join(str(v) for v in line) + "\n" for line in lines).encode())
