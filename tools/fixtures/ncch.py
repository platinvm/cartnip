"""3DS containers: NCCH."""

import random
from struct import pack

from .common import fields, pad, save


# pyctr (pip install pyctr==0.7.6) reads each file back and lists what it found, in the
# `*.fields` files: one "name value..." line per item, numbers in decimal. It ignores the media unit
# size in the flags, and the flag that marks compressed code, so the tests do not compare those.
import collections, hashlib, io
from pyctr.type.cci import CCIReader
from pyctr.type.cia import CIAReader, CIASection
from pyctr.crypto.engine import CryptoEngine
from pyctr.type.ncch import NCCHReader, NCCHSection

words32 = lambda *w: pack(f"<{len(w)}I", *w)
PROGRAM = 0x000400000FF3FF00


def tiny_romfs():
    """An IVFC wrapped level 3 with only the root directory."""
    none = 0xFFFFFFFF
    level3 = words32(0x28, 0x28, 12, 0x34, 0x18, 0x4C, 12, 0x58, 0, 0x58) + words32(0, none, none)
    level3 += words32(0, none, none, none, none, 0) + words32(none, none, none)
    ivfc = b"IVFC" + words32(0x10000, 0x20) + pack("<QQII", 0, 0x20, 12, 0) * 2
    ivfc += pack("<QQII", 0, len(level3), 12, 0) + words32(0x5C, 0)
    return pad(pad(ivfc, 0x1000) + level3, 0x200)


def tiny_exefs(code):
    table = b".code".ljust(8, b"\0") + words32(0, len(code))
    hashes = hashlib.sha256(code).digest()
    return table.ljust(0x140, b"\0") + hashes.rjust(0xC0, b"\0") + pad(code, 0x200)


def ncch(program, exheader=None, exefs=None, romfs=None, plain=b"", logo=b"", flags=4):
    """Lays the sections out in units, in the order the header lists them."""
    units = lambda d: len(d) // 0x200
    head = bytearray(0x200)
    head[0x100:0x104] = b"NCCH"
    head[0x108:0x110] = head[0x118:0x120] = pack("<Q", program)
    head[0x110:0x114] = b"00" + pack("<H", 2)
    head[0x150:0x15A] = b"CTR-P-TEST"
    head[0x18C:0x190] = bytes([1, 3 if exheader else 0, 0, flags])
    body, at = b"", 1
    if exheader:
        head[0x180:0x184] = words32(0x400)
        body += exheader
        at += units(exheader)
    for offset, section in ((0x190, plain), (0x198, logo), (0x1A0, exefs), (0x1B0, romfs)):
        if section:
            head[offset : offset + 8] = words32(at, units(section))
            body += section
            at += units(section)
    head[0x104:0x108] = words32(at)
    return bytes(head) + body


def read_ncch(data):
    engine = CryptoEngine(setup_b9_keys=False)
    engine.key_x = collections.defaultdict(int, engine.key_x)  # nothing is encrypted
    return NCCHReader(io.BytesIO(data), crypto=engine, case_insensitive=False, assume_decrypted=True)


def ncch_fields(name, data):
    with read_ncch(data) as r:
        lines = [("product_code", r.product_code), ("program_id", int(r.program_id, 16)),
                 ("marked_encrypted", int(not r.flags.no_crypto))]
        for label, section in (("extended_header", NCCHSection.ExtendedHeader), ("plain", NCCHSection.Plain),
                               ("logo", NCCHSection.Logo), ("exefs", NCCHSection.ExeFS), ("romfs", NCCHSection.RomFS)):
            region = r.sections.get(section)
            lines.append((label, region.offset, region.size) if region else (label, 0, 0))
        lines.append(("has_exefs", int(r.exefs is not None)))
        lines.append(("has_romfs", int(r.romfs is not None)))
        if r.exefs:
            assert r.exefs.open(".code").read() == exefs_code
        if r.romfs:
            assert list(r.romfs.get_info_from_path("/").contents) == []
    fields(name, lines)


exefs_code = bytes(random.Random(3).randrange(256) for _ in range(0x300))  # not the shared generator
exheader = bytearray(0x800)  # the extended header and its access descriptor
exheader[0xD] = 1  # the code is compressed
cxi = save("test.cxi", ncch(PROGRAM, bytes(exheader), tiny_exefs(exefs_code), tiny_romfs(),
                           plain=b"plain text".ljust(0x200, b"\0"), logo=bytes(range(256)) * 2, flags=4))
ncch_fields("test.cxi.fields", cxi)
# A data archive: no extended header, no ExeFS, and it says it is encrypted (pyctr is told otherwise).
cfa = save("test.cfa", ncch(PROGRAM + 1, romfs=tiny_romfs(), flags=0))
ncch_fields("test.cfa.fields", cfa)



def ncsd(parts, size=None):
    """`parts` maps a partition number to an NCCH; the first one starts at 0x4000."""
    head = bytearray(0x4000)
    head[0x100:0x104] = b"NCSD"
    head[0x108:0x110] = pack("<Q", PROGRAM)
    at = 0x4000 // 0x200
    for slot, data in parts.items():
        head[0x120 + 8 * slot : 0x128 + 8 * slot] = words32(at, len(data) // 0x200)
        at += len(data) // 0x200
    head[0x104:0x108] = words32(size or at)
    return bytes(head) + b"".join(parts.values())


def ncsd_fields(name, data):
    with CCIReader(io.BytesIO(data), load_contents=False) as r:
        lines = [("media_id", int(r.media_id, 16))]
        lines += [("partition", int(s), g.offset, g.size) for s, g in r.sections.items() if s >= 0]
    fields(name, lines)


cci = save("test.cci", ncsd({0: cxi, 1: cfa, 7: cfa}))
ncsd_fields("test.cci.fields", cci)


def cia(name, signature, contents, present, meta=b""):
    """`contents` is (id, index, type, data) for every content in the metadata; `present` the indexes kept."""
    chunks = b"".join(pack(">IHHQ", i, n, t, len(d)) + hashlib.sha256(d).digest() for i, n, t, d in contents)
    infos = (pack(">HH", 0, len(contents)) + hashlib.sha256(chunks).digest()).ljust(64 * 0x24, b"\0")
    head = bytearray(0xC4)
    head[0x4C:0x54] = pack(">Q", PROGRAM)
    head[0x9E:0xA0] = pack(">H", len(contents))
    head[0xA4:0xC4] = hashlib.sha256(infos).digest()
    size, pad_size = {0x10003: 0x200, 0x10004: 0x100}[signature], 0x3C
    tmd = pack(">I", signature) + bytes(size + pad_size) + bytes(head) + infos + chunks
    ticket, cert = b"T" * 0x350, b"C" * 0xA00
    kept = b"".join(d for _, n, _, d in contents if n in present)
    bitmap = bytearray(0x2000)
    for n in present:
        bitmap[n // 8] |= 0x80 >> (n % 8)
    data = words32(0x2020, 0, len(cert), len(ticket), len(tmd), len(meta)) + pack("<Q", len(kept)) + bitmap
    data = b"".join(pad(p, 64) for p in (data, cert, ticket, tmd)) + pad(kept, 64) + meta
    save(name, data)

    class NoKeys(CryptoEngine):
        def load_from_ticket(self, ticket):
            assert ticket[:4] == b"TTTT"

    with CIAReader(io.BytesIO(data), crypto=NoKeys(setup_b9_keys=False), load_contents=False) as r:
        lines = [(label, r.sections[s].offset, r.sections[s].size) for label, s in (
            ("certificates", CIASection.CertificateChain), ("ticket", CIASection.Ticket),
            ("tmd", CIASection.TitleMetadata), ("meta", CIASection.Meta)) if s in r.sections]
        for record in r.content_info:
            region = r.sections[record.cindex]
            lines.append(("content", int(record.id, 16), record.cindex, int(record.type.encrypted), region.offset, region.size))
            if not record.type.encrypted:  # reading the others would need the title key
                with r.open_raw_section(record.cindex) as f:
                    assert f.read() == next(d for _, n, _, d in contents if n == record.cindex)
        lines.append(("contents", len(r.content_info)))
        fields(name + ".fields", lines)
    return data


cia("test.cia", 0x10004, [(7, 0, 0, cxi), (9, 2, 0, cxi), (8, 5, 0, bytes(0x200))], {0, 2})
cia("meta.cia", 0x10003, [(1, 0, 1, cxi), (2, 1, 0, cfa), (3, 2, 1, cfa), (4, 3, 0, bytes(0x40))], {0, 1, 3}, bytes(range(256)) * 4)
