"""3DS SMDH."""

from .common import OUT, save


# Written here; pyctr 0.7.6 reads it back. test.smdh.fields has what pyctr found: one
# "language<tab>short<tab>long<tab>publisher" line per language, then the region lockout and the
# flags as numbers. The .rgb files are its icons, three bytes per pixel.
def smdh_fixtures():
    import io, random
    from struct import pack
    from pyctr.type.smdh import SMDH, region_names

    local = random.Random(36)  # not the shared generator
    names = ["日本語", "English", "Français", "Deutsch", "Italiano", "Español", "简体", "한국어",
             "Nederlands", "Português", "Русский", "繁體 🎮"]
    titles = b""
    for i in range(16):
        # Four slots are unused. One short name fills its field, with no terminator; Korean is empty.
        fields = [names[i] if i < 12 else "unused", f"Long description {i}\nsecond line", f"Publisher {i}"]
        if i == 2:
            fields[0] = "x" * 0x40
        if i == 7:
            fields = ["", "", ""]
        titles += b"".join(t.encode("utf-16le").ljust(n, b"\0") for t, n in zip(fields, (0x80, 0x100, 0x80)))
    settings = bytes(range(0x80, 0x90))  # age ratings
    settings += pack("<IIQI", 0x0000005B, 7, 8, 0x14A5) + pack("<BBHfI", 2, 1, 0, 1.0, 0xCAFE1234)
    icons = local.randbytes(24 * 24 * 2 + 48 * 48 * 2)
    smdh = save("test.smdh", b"SMDH" + pack("<HH", 1, 0) + titles + settings + bytes(8) + icons)
    assert len(smdh) == 0x36C0

    read = SMDH.load(io.BytesIO(smdh))
    lines = ["\t".join([n, *read.names[n]]).replace("\n", "\\n") for n in region_names]
    lockout = 0x7FFFFFFF if read.region_lockout.RegionFree else sum(
        1 << i for i, on in enumerate(read.region_lockout[:7]) if on)
    bits = (0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12)
    lines += [f"region_lockout\t{lockout}", f"flags\t{sum(1 << b for b, on in zip(bits, read.flags) if on)}"]
    (OUT / "test.smdh.fields").write_bytes("".join(l + "\n" for l in lines).encode())
    for name, rows in (("small", read.icon_small_array), ("large", read.icon_large_array)):
        save(f"test.smdh.{name}.rgb", bytes(c for row in rows for pixel in row for c in pixel))


smdh_fixtures()
