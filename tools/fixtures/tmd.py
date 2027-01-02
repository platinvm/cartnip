"""TMD."""

import hashlib
import io
import os
import re
import subprocess
import tempfile
import pathlib
from struct import pack

from pyctr.type.tmd import TitleMetadataReader

from .common import fields, pad, save


# Written here, as no installed tool writes a TMD with every signature type. Read back by two readers that
# write what they found next to the file:
#  * pyctr 0.7.6 (MIT, pip install pyctr==0.7.6), `TitleMetadataReader`, in `*.fields`: title id, save sizes, title
#    version, the content info records that are not empty and the content chunk records, numbers in decimal, hashes
#    in hex. It also checks the hashes of the records, so the files are valid in that.
#  * ctrtool 1.3.0 (3DSGuy/Project_CTR, commit d52c2b0e788c2d085763d7c5dcc4b2edd9ffb7d8, built with `make deps && make`
#    in ctrtool/; CTRTOOL names the program; the repository has no licence file at its root, and it is only run), in
#    `*.ctrtool`: what its text shows, as one "name value" line per item: signature type, issuer, title id, title
#    version, save size, and the content id, flags, size and hash of each content. Fields that neither reads are
#    the version, the revocation list versions, the system version, the type, the group, the access rights and the
#    boot content: their offsets rest on 3dbrew only.
# Where a reader refuses a value (ctrtool wants a system version of 0 and RSA-2048), the file is still written, and
# that reader's dump is left out.
SIGNATURES = {0x10000: (0x200, 0x3C), 0x10001: (0x100, 0x3C), 0x10002: (0x3C, 0x40),
              0x10003: (0x200, 0x3C), 0x10004: (0x100, 0x3C), 0x10005: (0x3C, 0x40)}


def tmd(signature, contents, ranges=None, boot=1, system=0, title=0x0004000000055D00, version=0x1C20):
    """`contents` is (id, index, type, size, hash) for every content; `ranges` the (offset, count) of the info records."""
    chunks = b"".join(pack(">IHHQ", i, n, t, s) + h for i, n, t, s, h in contents)
    ranges = ranges if ranges is not None else [(0, len(contents))] if contents else []
    infos = b"".join(pack(">HH", a, n) + hashlib.sha256(chunks[a * 0x30:(a + n) * 0x30]).digest() for a, n in ranges)
    infos = infos.ljust(64 * 0x24, b"\0")
    size, padding = SIGNATURES[signature]
    head = bytearray(0xC4)
    head[0:0x40] = b"Root-CA00000003-CP0000000b".ljust(0x40, b"\0")
    head[0x40:0x43] = bytes([1, 2, 3])
    head[0x44:0x4C] = pack(">Q", system)
    head[0x4C:0x54] = pack(">Q", title)
    head[0x54:0x58] = pack(">I", 0x40)
    head[0x58:0x5A] = pack(">H", 0x1234)
    head[0x5A:0x62] = pack("<II", 0x80000, 0x20000)
    head[0x66] = 1
    head[0x98:0x9C] = pack(">I", 0x11)
    head[0x9C:0xA2] = pack(">HHH", version, len(contents), boot)
    head[0xA4:0xC4] = hashlib.sha256(infos).digest()
    signature_bytes = bytes((i * 7 + 3) & 0xFF for i in range(size))
    return pack(">I", signature) + signature_bytes + bytes(padding) + bytes(head) + infos + chunks


def sha(text):
    return hashlib.sha256(text).digest()


def ctrtool_lines(text):
    """What ctrtool's tree shows, as neutral lines."""
    lines = []
    for raw in text.splitlines():
        m = re.match(r"^[| \\-]*?(\w+):\s*(.*?)\s*$", raw)
        if not m:
            continue
        key, value = m.groups()
        if key in ("SigType", "Issuer", "TitleId", "SaveDataSize", "ContentId", "Encrypted", "Optional", "Size", "Hash") and value:
            lines.append((key.lower(), value))
        elif key == "TitleVersion":
            lines.append((key.lower(), value.split()[0]))
    return lines


def tmd_file(name, data):
    save(name, data)
    reader = TitleMetadataReader.load(io.BytesIO(data))
    lines = [("title_id", reader.title_id), ("save_size", reader.save_size), ("srl_save_size", reader.srl_save_size),
             ("title_version", int(reader.title_version)), ("content_count", reader.content_count)]
    lines += [("info", r.index_offset, r.command_count, r.hash.hex()) for r in reader.info_records]
    lines += [("chunk", int(c.id, 16), c.cindex, int(c.type), c.size, c.hash.hex()) for c in reader.chunk_records]
    fields(name + ".fields", lines)
    with tempfile.TemporaryDirectory() as tmp:
        path = pathlib.Path(tmp) / name
        path.write_bytes(data)
        run = subprocess.run([os.environ["CTRTOOL"], "-t", "tmd", path], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    if run.returncode == 0:
        fields(name + ".ctrtool", ctrtool_lines(run.stdout))
    else:
        print(f"{name}: ctrtool says: {run.stderr.strip()}")


chunk = lambda i: (0x100 + i, i, [0, 0x4001, 0x8004, 0x4000, 2, 1][i % 6], 0x1000 * (i + 1), sha(bytes([i])))
for code in SIGNATURES:
    tmd_file(f"sig{code:x}.tmd", tmd(code, [chunk(0), chunk(1), chunk(2)], ranges=[(0, 2), (2, 1)]))
tmd_file("empty.tmd", tmd(0x10004, []))
tmd_file("many.tmd", tmd(0x10004, [chunk(i) for i in range(70)], ranges=[(0, 64), (64, 6)], boot=3))
# A title that asks for a system version: ctrtool refuses it.
tmd_file("system.tmd", tmd(0x10004, [chunk(0)], system=0x0002004000000000, title=0x0004013000001102))
