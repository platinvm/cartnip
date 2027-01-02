"""SARC."""

import random
from struct import pack

from .common import OUT, save
from . import nsbtx  # noqa: F401  (reads files that it writes)


# oead (pip install oead==1.3.0, a community library by zeldamods) writes the archives and reads them back.
# `*.files` holds what it found, in archive order (sorted by hash): each name and file after its
# length.
import oead


def sarc_fixtures():
    own = random.Random(2)  # not the shared generator, so other sections keep their bytes
    sarc_files = {
        "blyt/menu.bin": b"layout",
        "timg/a.bclim": b"image",
        "z": b"",
        "a/very/deep/path/with/a/long/name.bin": bytes(own.randrange(256) for _ in range(301)),
        "msg/\u00fc.txt": "h\u00e9".encode(),
        "bin": b"\x00\xff" * 33,
    }
    sarc_files.update({f"n{i}": bytes([i]) * i for i in range(20)})

    def sarc(name, endianness, alignment=1, sarc_files=sarc_files):
        writer = oead.SarcWriter(endianness)
        writer.set_min_alignment(alignment)
        for path, content in sarc_files.items():
            writer.files[path] = oead.Bytes(content)
        data = save(name, bytes(writer.write()[1]))
        found = list(oead.Sarc(data).get_files())
        assert {f.name: bytes(f.data) for f in found} == sarc_files
        save(name.replace(".sarc", ".files"), b"".join(
            pack("<I", len(f.name.encode())) + f.name.encode() + pack("<I", len(f.data)) + bytes(f.data)
            for f in found))

    sarc("layout.sarc", oead.Endianness.Little)
    sarc("layout.be.sarc", oead.Endianness.Big)
    sarc("layout.aligned.sarc", oead.Endianness.Little, 0x80)
    # Two paths with the same hash (found by trying random names): the names tell them apart.
    sarc("clash.sarc", oead.Endianness.Little, 1, {"pvcrdcm": b"first", "aybooqd": b"second"})


sarc_fixtures()



def model_fixture():
    """A model with every kind of node, material and shape command that the reader knows.

    Nothing here checks it: `model.vertices`, which is not written by this script, came from
    romkit's renderer reading `model.nsbmd`. Its TEX0 block is the one ndspy wrote for
    `textures.nsbtx`.
    """
    from struct import unpack_from
    nsbtx = (OUT / "textures.nsbtx").read_bytes()
    def dictionary(entries):
        size = len(entries[0][1])
        tree = 12 + 4 * len(entries)
        body = b"".join(d for _, d in entries) + b"".join(n.encode().ljust(16, b"\0") for n, _ in entries)
        head = pack("<BBHHHI", 0, len(entries), tree + 4 + len(body), 8, tree, 0x17F).ljust(tree, b"\0")
        return head + pack("<HH", size, 4 + size * len(entries)) + body


    def section(items, base=0):
        """A dictionary of offsets followed by what they lead to."""
        at = base + len(dictionary([(n, bytes(4)) for n, _ in items]))
        entries = []
        for name, data in items:
            entries.append((name, words32(at)))
            at += len(data)
        return dictionary(entries) + b"".join(d for _, d in items)


    words32 = lambda *w: pack(f"<{len(w)}I", *(x & 0xFFFFFFFF for x in w))
    fx = lambda *v: words32(*(round(x * 4096) for x in v))
    half = lambda *v: pack(f"<{len(v)}h", *(round(x * 4096) for x in v))
    nodes = section([
        ("root", pack("<HH", 2 | 4, 0) + fx(1, 2, 3)),
        ("arm", pack("<HH", 1 | 4 | 8 | 4 << 4 | 1 << 8 | 1 << 9, 0) + half(0.6, 0.8)),
        ("hand", pack("<H", 0) + half(0.5) + fx(-1, 0, 0.5) + half(0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8) + fx(2, 1, 0.5)),
    ])


    def gpu(*commands):
        out = b""
        for i in range(0, len(commands), 4):
            group = commands[i : i + 4]
            out += bytes(c for c, *_ in group).ljust(4, b"\0") + b"".join(words32(*p) for _, *p in group)
        return out


    p16 = lambda a, b=0: round(a * 4096) & 0xFFFF | (round(b * 4096) & 0xFFFF) << 16
    p10 = lambda *v: sum((x & 0x3FF) << 10 * i for i, x in enumerate(v))
    uv = lambda s, t: round(s * 16) & 0xFFFF | (round(t * 16) & 0xFFFF) << 16
    quad = gpu((0x40, 1), (0x20, 0x1234), (0x21, p10(0, 511, -511)), (0x22, uv(0, 0)), (0x23, p16(0, 0), p16(1)),
               (0x22, uv(16, 0)), (0x24, p10(64, -64, 32)), (0x22, uv(16, 16)), (0x25, p16(1, 1)), (0x26, p16(0, 2)), (0x41,),
               (0x40, 2), (0x27, p16(1, -1)), (0x28, p10(100, -100, 5)), (0x28, p10(7, 9, 11)), (0x28, p10(-400, 3, 500)), (0x28, p10(1, 2, 3)))
    more = gpu((0x14, 1), (0x1B, *[4096 * 2] * 3), (0x1C, 4096, 0, -4096), (0x30, 0x8000 | 0x7C1F), (0x29, 0), (0x40, 3),
               (0x23, p16(0, 0), 0), (0x23, p16(1, 0), 0), (0x23, p16(0, 1), 0), (0x23, p16(1, 1), 0), (0x24, p10(9, 9, 9)),
               (0x24, p10(5, 200, 5)), (0x40, 0), (0x15,), (0x23, p16(2, 2), 0), (0x24, p10(1, 2, 3)), (0x25, p16(-1, -2)), (0x41,))
    shape_list = [("body", quad), ("trim", more)]
    shapes3d = section([(n, words32(0, 0, 16, len(c)) + c) for n, c in shape_list])
    mat = lambda colors, polygon, texture, fl, tail: words32(0x2C0000, colors, 0x294A0000, polygon, -1, texture, -1) + pack("<HHHH", 0, fl, 16, 16) + fx(1, 1) + tail
    mats = [("skin", mat(0x56B5FFFF, 1 << 7 | 31 << 16, 1 << 16 | 1 << 18, 1 | 4, fx(2, 0.5) + fx(0.25, -1))),
            ("photo", mat(0x12340123, 3 << 6 | 3 | 20 << 16, 1 << 17, 2 | 8, bytes(4)))]
    mat_dict_len = len(dictionary([(n, bytes(4)) for n, _ in mats]))
    mat_part = section(mats, 4)
    one_len = len(dictionary([("x", bytes(4))]))
    tex_at = 4 + len(mat_part)
    users = tex_at + 2 * one_len
    mat_part = pack("<HH", tex_at, tex_at + one_len) + mat_part
    mat_part += dictionary([("sixteen", pack("<HBB", users, 1, 0))]) + dictionary([("glass", pack("<HBB", users, 2, 0))]) + bytes([0, 1, 0, 0])
    program = bytes([0x26, 0, 0, 0, 1, 0x06, 1, 0, 0, 0x66, 2, 1, 0, 2, 1, 0x02, 0, 1, 0x09, 3, 2, 1, 0, 128, 2, 1, 128, 0x0B,
                     0x04, 0, 0x05, 0, 0x2B, 0x03, 2, 0x04, 1, 0x05, 1, 0x47, 0, 1, 0x05, 0, 0x04, 0, 0x05, 1, 0x01])
    program = program.ljust(-(-len(program) // 4) * 4, b"\0")
    # 3 nodes' inverse bind matrices, random in (-2, 2). Kept as bytes, because the romkit
    # reference was made from these.
    binds = bytes.fromhex(
        "f20d000017140000c8e3ffff79030000f40f0000f9f4ffffab170000050c0000"
        "0a1d0000801100002ee0ffffab1d000051f5ffff6200000062090000b5e1ffff"
        "0114000050110000dafeffffbee4ffff6219000044f1ffff37010000fb140000"
        "bd120000f01f0000a5f2ffffdc030000d2ecffff76f4ffff8e0e0000a2f2ffff"
        "281d00006af3ffff2b04000021e7fffff3f1ffff48edffffdbedffff10efffff"
        "871a00006e17000053f4ffff72120000d9feffff8a1f0000b2e6ffffcde4ffff"
        "25f0ffffe70e00004ae1ffffa0feffffade0ffff3303000028e3ffff27e6ffff"
        "61e3ffff6f07000092e6ffff2ce6fffff8f1ffff4218000010efffff"
    )
    at = [0x40 + len(nodes)]
    for part in (program, mat_part, shapes3d, binds):
        at.append(at[-1] + len(part))
    body = bytearray(0x40)
    body[:0x14] = words32(at[4], *at[:4])
    body[0x17:0x1A] = bytes([3, 2, 2])
    body[0x1C:0x24] = fx(4, 0.25)
    body[0x2C:0x3C] = half(-1, -2, -3, 2, 4, 6) + fx(2)
    model = bytes(body) + nodes + program + mat_part + shapes3d + binds
    mdl0 = section([("figure", model)], 8)
    tex0 = nsbtx[unpack_from("<I", nsbtx, 16)[0] :]
    blocks3d = [b"MDL0" + words32(8 + len(mdl0)) + mdl0, tex0]
    save("model.nsbmd", b"BMD0" + pack("<HHIHH", 0xFEFF, 2, 24 + sum(map(len, blocks3d)), 16, 2)
         + words32(24, 24 + len(blocks3d[0])) + b"".join(blocks3d))


model_fixture()
