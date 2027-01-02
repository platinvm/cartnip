"""3DS ExeFS."""

from .common import OUT, save


# Written here; pyctr 0.7.6 reads it back. test.exefs.fields has one line per file that pyctr found:
# "name offset size sha256", the offset counting from the start of the file.
def exefs_fixtures():
    import hashlib, io, random
    from struct import pack
    from pyctr.type.exefs import ExeFSReader

    local = random.Random(37)  # not the shared generator
    # Slot 2 is unused; one name takes all eight bytes, and one file is empty.
    slots = [(".code", 0x433), ("banner", 0x200), None, ("icon", 0x36), ("logo", 0), ("eightchr", 1)]
    table, hashes, body, contents = bytearray(0xA0), bytearray(0x140), b"", {}
    for i, slot in enumerate(slots):
        if slot is None:
            continue
        name, size = slot
        contents[name] = local.randbytes(size)
        table[i * 16 : i * 16 + 16] = name.encode().ljust(8, b"\0") + pack("<II", len(body), size)
        hashes[(9 - i) * 32 : (10 - i) * 32] = hashlib.sha256(contents[name]).digest()
        body += contents[name] + bytes(-size % 0x200)
    exefs = save("test.exefs", bytes(table) + bytes(0x20) + bytes(hashes) + body)

    lines = []
    with ExeFSReader(io.BytesIO(exefs)) as r:
        for name, entry in r.entries.items():
            with r.open(name, normalize=False) as f:
                assert f.read() == contents[name]
            lines.append(f"{name} {0x200 + entry.offset} {entry.size} {entry.hash.hex()}")
    assert len(lines) == len(contents)
    (OUT / "test.exefs.fields").write_bytes("".join(l + "\n" for l in lines).encode())


exefs_fixtures()
