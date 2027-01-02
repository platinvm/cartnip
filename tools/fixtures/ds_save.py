"""DS saves: raw, DeSmuME .dsv and no$gba."""

import os
import random
import subprocess
import tempfile
import zlib
from pathlib import Path
from struct import pack

from .common import save

# DeSmuME (src/mc.cpp, GPL, https://github.com/TASEmulators/desmume) reads saves: its no$gba reader
# (`readNoGbaSaveInfo`, `hasNoGbaData`, `no_gba_unpackSAV`), `trim` and `pad_up_size` were copied, by
# hand and outside this repository, into a program with a small `main` that repeats the check of
# `readFooter` for the .dsv footer. For each file given it prints `dsv <written> <padded> <type> <addr>
# <size> <data length>`, `nogba <size> <crc32>` or `raw <length>`; with no argument it reads lines
# `pad <n>` and `trim <hex>` from stdin. Set DESMUME_SAVE to it. No$gba has no writer at hand, so
# the script writes the no$gba files and DeSmuME reads them back.
READER = os.environ["DESMUME_SAVE"]

TEXT = b"|<--Snip above here to create a raw sav by excluding this DeSmuME savedata footer:"
COOKIE = b"|-DESMUME SAVE-|"


def dsv(data, written, padded, kind, addr, size, version=0):
    return data + TEXT + pack("<6I", written, padded, kind, addr, size, version) + COOKIE


def nogba(data, method):
    head = b"NocashGbaBackupMediaSavDataFile\x1a" + bytes(0x40 - 0x20) + b"SRAM"
    if method == 0:
        return head + pack("<II", 0, len(data)) + data
    stream, i = b"", 0
    while i < len(data):
        run = 1
        while i + run < len(data) and data[i + run] == data[i] and run < 0xFFFF:
            run += 1
        if run >= 4:
            stream += (bytes([0x80 + run, data[i]]) if run < 0x80 else bytes([0x80]) + bytes([data[i]]) + pack("<H", run))
            i += run
        else:
            j = i
            while j < len(data) and j - i < 0x7F and not (j + 4 <= len(data) and len(set(data[j : j + 4])) == 1):
                j += 1
            j = max(j, i + 1)
            stream += bytes([j - i]) + data[i:j]
            i = j
    stream += b"\0"
    return head + pack("<III", 1, len(stream), len(data)) + stream


def ds_save_fixtures():
    r = random.Random(29)
    noise = lambda n: bytes(r.randrange(256) for _ in range(n))

    def memory(n, used):
        return noise(used) + b"\xff" * (n - used)

    cases = {}
    for n in (512, 8192, 32768, 65536):
        cases[f"raw_{n}.sav"] = memory(n, n // 3)
    cases["raw_1000.sav"] = memory(1000, 600)
    cases["raw_16.sav"] = memory(16, 5)
    cases["dsv_512.dsv"] = dsv(memory(512, 100), 100, 512, 1, 1, 512)
    cases["dsv_8192.dsv"] = dsv(memory(8192, 3000), 3000, 8192, 2, 2, 8192)
    cases["dsv_65536.dsv"] = dsv(memory(65536, 40000), 40000, 65536, 3, 3, 65536)
    cases["dsv_odd.dsv"] = dsv(noise(300), 0xFFFFFFFF, 7, 0, 0xFFFFFFFF, 1)
    cases["dsv_version1.dsv"] = dsv(noise(512), 1, 512, 1, 1, 512, version=1)
    cases["dsv_only_footer.dsv"] = dsv(b"", 0, 0, 0, 0, 0)
    mixed = memory(8192, 2000)
    mixed = mixed[:1000] + b"\x00" * 600 + mixed[1600:3000] + b"\x55" * 200 + mixed[3200:]
    for method in (0, 1):
        cases[f"nogba_m{method}_8192.sav"] = nogba(mixed, method)
    cases["nogba_m1_512_blank.sav"] = nogba(b"\xff" * 512, 1)
    cases["nogba_m1_run300.sav"] = nogba(noise(10) + b"\x07" * 300 + noise(10), 1)
    cases["nogba_m1_long.sav"] = nogba(b"\xff" * 70000 + noise(20), 1)
    # The most a stream can cost: two bytes for each byte (a literal of one byte, or a run of one), and the end.
    wasteful = noise(40)
    for name, stream in (
        ("literal", b"".join(bytes([1, b]) for b in wasteful)),
        ("run", b"".join(bytes([0x81, b]) for b in wasteful)),
    ):
        stream += b"\0"
        cases[f"nogba_m1_wasteful_{name}.sav"] = (
            b"NocashGbaBackupMediaSavDataFile\x1a" + bytes(0x20) + b"SRAM" + pack("<III", 1, len(stream), 40) + stream
        )
    cases["nogba_m0_512.sav"] = nogba(memory(512, 50), 0)
    small = memory(64, 20)
    damage = {
        "dsv": dsv(small, 20, 64, 1, 1, 64),
        "nogba_m0": nogba(small, 0),
        "nogba_m1": nogba(small[:20] + b"\xff" * 44, 1),
    }

    def run(files):
        with tempfile.TemporaryDirectory() as tmp:
            paths = []
            for i, data in enumerate(files):
                paths.append(str(Path(tmp) / str(i)))
                Path(paths[-1]).write_bytes(data)
            out = []
            for start in range(0, len(paths), 500):
                out += subprocess.run([READER, *paths[start : start + 500]], capture_output=True, text=True, check=True).stdout.split("\n")[:-1]
            assert len(out) == len(files)
            return out

    said = run(list(cases.values()))
    index = []
    for (name, data), line in zip(cases.items(), said):
        save(f"ds_save_{name}", data)
        index.append(f"ds_save_{name} {line}")
    save("ds_save.index", ("\n".join(index) + "\n").encode())

    for name, p in damage.items():
        save(f"ds_save_damage.{name}", p)
        variants = []
        for i in range(len(p)):
            for v in sorted({0, 1, 0x7F, 0x80, 0xFF, p[i] ^ 0x55} - {p[i]}):
                variants.append(p[:i] + bytes([v]) + p[i + 1 :])
        variants += [p[:n] for n in range(len(p))]
        save(f"ds_save_damage.{name}.desmume", ("\n".join(run(variants)) + "\n").encode())

    # `pad` and `trim` of DeSmuME, asked for the lengths and the data the test tries.
    lines, asked = [], []
    for n in [0, 1, 511, 512, 513, 8191, 8192, 8193, 32768, 32769, 65537, 200000, 262144, 262145, 1 << 20, (1 << 20) + 1,
              64 << 20, (64 << 20) + 1, 100000000]:
        lines.append(f"pad {n}")
        asked.append(str(n))
    rows = [b"\xff" * 16, b"\x00" + b"\xff" * 15, b"\xff" * 15 + b"\x00", b"\x12" * 16]
    pieces = [b"", b"\xff" * 5, b"\x00" * 3]
    shapes = []
    for a in rows:
        for b in rows:
            for c in rows:
                for lead in pieces:
                    shapes.append(lead + a + b + c)
                    shapes.append(lead + a + b + c + pieces[1])
    shapes += [b"", b"\xff", b"\xff" * 15, b"\xff" * 16, b"\xff" * 17, b"\x00" * 16, b"\x00" * 17]
    for s in shapes:
        lines.append(f"trim {s.hex()}")
    out = subprocess.run([READER], input="\n".join(lines) + "\n", capture_output=True, text=True, check=True).stdout.split("\n")[:-1]
    result = [f"pad {n} {o}" for n, o in zip(asked, out[: len(asked)])]
    result += [f"trim {s.hex()} {o}" for s, o in zip(shapes, out[len(asked) :])]
    save("ds_save.padtrim", ("\n".join(result) + "\n").encode())


ds_save_fixtures()
