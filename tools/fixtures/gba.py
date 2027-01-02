"""GBA."""

import pathlib
import shutil
import subprocess
import tempfile
from struct import pack

from .common import OUT, rng, save
from . import ds_graphics  # noqa: F401  (runs after it: they share the random generator, which must be used in this order)


# gbafix from devkitPro/gba-tools (commit 054d507, built with `gcc gbafix.c -o gbafix`) writes the
# header: it sets the fixed byte and the checksum, and the title, game code, maker code and version
# given to it. Sixteen random headers, for which what went in and the checksum that came out are
# written next to them: 12 bytes of title, 4 of game code, 2 of maker code, version, checksum.
# The logo gbafix writes is zeroed, as nothing reads it.
gbafix = shutil.which("gbafix")
assert gbafix, "gbafix is needed for the GBA fixtures, see above"
chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 _"
headers, fields = b"", b""
for _ in range(16):
    title = "".join(rng.choice(chars) for _ in range(rng.randrange(1, 13))).strip() or "X"
    code = "".join(rng.choice(chars[:36]) for _ in range(4))
    maker = "".join(rng.choice(chars[:36]) for _ in range(2))
    version = rng.randrange(256)
    with tempfile.TemporaryDirectory() as tmp:
        rom = pathlib.Path(tmp) / "rom.gba"
        rom.write_bytes(bytes(rng.randrange(256) for _ in range(0xC0)))
        subprocess.run([gbafix, rom, "-t" + title, "-c" + code, "-m" + maker, "-r" + str(version)],
                       check=True, capture_output=True)
        header = bytearray(rom.read_bytes())
    header[4:0xA0] = bytes(0x9C)
    assert header[0xB2] == 0x96 and header[0xA0:0xA0 + len(title)] == title.encode()
    headers += header
    fields += title.encode().ljust(12, b"\0") + (code + maker).encode() + bytes([version, header[0xBD]])
save("gba_headers.bin", headers)
save("gba_headers.fields", fields)

# A ROM of 15 KB: the first header, a table of pointers in three mirrors of the cartridge (and a few
# words that lead nowhere), and four compressed blocks, each at a multiple of 4 and followed by
# zeros. `gba.layout` lists what is where: offset, pointer to it, and the file it decompresses to.
blocks = [
    ("plain.lz10", "plain.bin", 0x0800_0000),
    ("small.huff8", "small.bin", 0x0A00_0000),
    ("small.huff4", "small.bin", 0x0C00_0000),
    ("runs.rle", "runs.bin", 0x0800_0000),
]
rom = bytearray(headers[:0xC0]) + bytearray(0x40)
layout = ""
for i, (packed, plain, base) in enumerate(blocks):
    offset = len(rom)
    rom[0xC0 + i * 4:0xC4 + i * 4] = pack("<I", base + offset)
    rom += (OUT / packed).read_bytes() + bytes(8)
    rom += bytes(-len(rom) % 4)
    layout += f"{offset:x} {base + offset:08x} {plain}\n"
rom[0xC0 + 16:0xC0 + 28] = pack("<III", 0x0300_0000, 0x0800_0000 + len(rom), 0x0E00_0010)  # not in the ROM
rom[0xC0 + 28:0xC0 + 32] = pack("<I", 0x0801_0000)  # past the end
save("gba.gba", bytes(rom))
save("gba.layout", layout.encode())
