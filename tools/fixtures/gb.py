"""Game Boy: header and checksums."""

import pathlib
import random
import subprocess
import tempfile

from .common import fields, save


# RGBDS 1.0.5 `rgbfix` (MIT, https://github.com/gbdev/rgbds, prebuilt release binary; RGBFIX names
# the program) writes the logo, the header fields and both checksums of synthetic ROMs: what it was
# told is recorded in gb.fields. For the headers of ROMs too big to keep (every size code) and of
# every cartridge type `rgbfix -m list` knows, only the 0x150 bytes of the header are kept.
def gb_fixtures():
    import os

    rgbfix = os.environ.get("RGBFIX", "rgbfix")
    r = random.Random(21)

    def fix(data, *args):
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "rom.gb"
            path.write_bytes(data)
            subprocess.run([rgbfix, "-v", "-p", "0xFF", *args, str(path)], check=True, capture_output=True)
            return path.read_bytes()

    def rom(size):
        # Mostly zeros so that it stays small, with an entry point and some random bytes.
        data = bytearray(size)
        data[0x100:0x104] = bytes([0, 0xC3, 0x50, 0x01])
        for _ in range(64):
            data[r.randrange(0x150, size)] = r.randrange(256)
        return data

    # name, size, rgbfix arguments, title, fields: cgb flag (the last letter of a 16-letter title), sgb flag, type, ram code, destination,
    # old licensee, new licensee, version
    cases = [
        ("plain", 0x8000, ["-t", "PLAIN"], "PLAIN", (0, 0, 0x00, 0, 0, 0, "-", 0)),
        ("color", 0x8000, ["-C", "-t", "COLORONLY", "-m", "MBC5+RAM+BATTERY", "-r", "3", "-n", "2", "-j",
                           "-k", "01", "-l", "0x33", "-s"], "COLORONLY", (0xC0, 3, 0x1B, 3, 1, 0x33, "01", 2)),
        ("both", 0x8000, ["-c", "-t", "FIFTEENCHARSTIT", "-m", "MBC3+TIMER+RAM+BATTERY", "-r", "2"],
         "FIFTEENCHARSTIT", (0x80, 0, 0x10, 2, 0, 0, "-", 0)),
        ("id", 0x8000, ["-c", "-i", "ABCD", "-t", "ELEVENCHARS", "-k", "ZZ", "-l", "0x33"],
         "ELEVENCHARS", (0x80, 0, 0x00, 0, 0, 0x33, "ZZ", 0)),
        ("old", 0x8000, ["-t", "SIXTEENCHARSTITL", "-m", "MBC1+RAM+BATTERY", "-r", "5", "-l", "0x01", "-n", "255"],
         "SIXTEENCHARSTITL", (ord("L"), 0, 0x03, 5, 0, 1, "-", 255)),
        # Padded to the next size by rgbfix, which writes the size code for it.
        ("padded", 0x9000, ["-t", "PADDED", "-m", "MBC2+BATTERY"], "PADDED", (0, 0, 0x06, 0, 0, 0, "-", 0)),
        ("bank4", 0x20000, ["-t", "BANK4", "-m", "MBC1"], "BANK4", (0, 0, 0x01, 0, 0, 0, "-", 0)),
    ]
    lines = []
    for name, size, args, title, (cgb, sgb, kind, ram, dest, old, new, version) in cases:
        data = rom(size)
        # Nothing in the rest of the header is left to chance.
        data[0x104:0x150] = bytes(0x4C)
        out = fix(bytes(data), *args)
        assert out[0x134:0x134 + len(title)] == title.encode()
        save("gb_" + name + ".gb", out)
        lines.append(("gb_" + name + ".gb", len(out), title, cgb, sgb, kind, ram, dest, old, new, version))
    fields("gb.fields", lines)

    # One header per size code, from a ROM of that size.
    sizes = b""
    for code in range(9):
        data = bytearray(0x8000 << code)
        out = fix(bytes(data), "-t", "SIZE")
        assert out[0x148] == code, (code, out[0x148])
        sizes += out[:0x150]
    save("gb_sizes.bin", sizes)

    # One header per cartridge type and RAM size, with the name rgbfix was given.
    listing = subprocess.run([rgbfix, "-m", "list"], check=True, capture_output=True, text=True).stdout
    names = []
    for line in listing.split("Accepted MBC names:")[1].split("TPP1")[0].splitlines():
        for item in line.split(","):
            item = item.strip()
            if "($" in item:
                names.append((item.split(" ")[0], int(item.split("($")[1][:2], 16)))
    types, rows = b"", []
    for i, (kind, code) in enumerate(names):
        out = fix(bytes(0x8000), "-m", kind, "-r", str(i % 6))
        assert out[0x147] == code
        types += out[:0x150]
        rows.append((kind, code, i % 6))
    save("gb_types.bin", types)
    fields("gb_types.fields", rows)


gb_fixtures()
