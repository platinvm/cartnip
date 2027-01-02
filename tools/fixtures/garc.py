"""3DS archives: GARC."""

import pathlib
import random
import tempfile
from struct import pack

from .common import OUT, save
from ._pk3ds import pk3ds_ref


# Our own code writes most of the archives, as no tool reads or writes them for Python. What they
# mean is read by pk3DS (GPL, C#, commit recorded in the pull request): `Pk3dsRef garc-dump`, built
# from tools/Pk3dsRef and pk3DS's own GARC.cs, writes `*.dump` (offsets, lengths and bytes of each
# file, slot by slot). pk3DS also writes `packed4.garc` and `packed6.garc` from a folder, with its
# own packer. Needs PK3DS_CTR (the folder pk3DS.Core/CTR of a pk3DS checkout) and `dotnet`
# (DOTNET, or on PATH).
def garc_fixtures():
    r = random.Random(11)

    def garc(version, entries, pad=4):
        head_size = 0x1C if version == 4 else 0x24
        fato = b"OTAF" + pack("<IHH", 12 + 4 * len(entries), len(entries), 0xFFFF)
        fatb_body, data, offset, files = b"", b"", 0, 0
        for slots in entries:
            fato += pack("<I", len(fatb_body))
            fatb_body += pack("<I", sum(1 << s for s in slots))
            for slot in sorted(slots):
                content = slots[slot]
                padded = content + b"\xff" * (-len(content) % pad)
                fatb_body += pack("<III", len(data), len(data) + len(padded), len(content))
                data += padded
                files += 1
        fatb = b"BTAF" + pack("<II", 12 + len(fatb_body), files) + fatb_body
        fimg = b"BMIF" + pack("<II", 12, len(data))
        start = head_size + len(fato) + len(fatb) + len(fimg)
        largest = max((len(c) for s in entries for c in s.values()), default=0)
        padded = largest + -largest % pad
        head = b"CRAG" + pack("<IHHIII", head_size, 0xFEFF, version << 8, 4, start, start + len(data))
        head += pack("<I", largest) if version == 4 else pack("<III", padded, largest, pad)
        return head + fato + fatb + fimg + data

    blob = lambda n: bytes(r.randrange(256) for _ in range(n))
    entries = [
        {0: b"one"},
        {0: b"two", 2: b"4"},
        {},
        {0: b""},
        {5: blob(10), 31: blob(41)},
        {i: blob(r.randrange(1, 9)) for i in range(0, 32, 3)},
        {7: blob(300)},
    ]
    files = {
        "files4.garc": garc(4, entries),
        "files6.garc": garc(6, entries),
        "files6_pad.garc": garc(6, entries, 0x80),
        "files_none.garc": garc(4, []),
    }
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        # The first entry is a folder. pk3DS's packer gives a folder after a file the slots of the
        # file before, so that is the only one.
        (tmp / "in" / "0").mkdir(parents=True)
        for slot in (0, 2, 5):
            (tmp / "in" / "0" / str(slot)).write_bytes(blob(5 + slot))
        for i, size in enumerate((1, 4, 7, 64), 1):
            (tmp / "in" / str(i)).write_bytes(blob(size))
        for version in (4, 6):
            pk3ds_ref("garc-pack", f"{version}00", 4, tmp / f"packed{version}.garc", tmp / "in")
            files[f"packed{version}.garc"] = (tmp / f"packed{version}.garc").read_bytes()
    for name, data in files.items():
        save(name, data)
    dump = pk3ds_ref("garc-dump", *(OUT / n for n in files))
    assert "error" not in dump
    for name in files:
        save(name + ".dump", (dump.split(f"== {name}\n", 1)[1].split("\n== ", 1)[0].rstrip("\n") + "\n").encode())


garc_fixtures()
