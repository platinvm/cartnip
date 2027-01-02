"""Several formats at once."""

import ndspy.fnt
import ndspy.lz10
import ndspy.narc
import ndspy.rom
import ndspy.soundWaveArchive

from .common import OUT, pad, save
from .ncch import CCIReader, CIAReader, CryptoEngine, PROGRAM, cia, ncch, ncsd, read_ncch


# One DS ROM and one 3DS title with other test files inside, for the `cartnip` crate. The files
# inside are the ones written above, so their expected contents are the files already there.
# ndspy 4.2.0 writes the ROM, NARC, SDAT and the compressed blocks and reads them back. The title
# is written here and pyctr 0.7.6 unpacks it again; oead 1.3.0 writes and reads the SARC.
def nested_ds_fixture():
    import ndspy.codeCompression, ndspy.fnt, ndspy.lz10, ndspy.narc, ndspy.rom
    import ndspy.soundArchive, ndspy.soundWaveArchive

    get = lambda name: (OUT / name).read_bytes()
    # LZ11 without matches, which any reader accepts: ndspy has no LZ11 writer.
    def lz11(data):
        body = b"".join(b"\0" + data[i : i + 8] for i in range(0, len(data), 8))
        return b"\x11" + len(data).to_bytes(3, "little") + body

    import nlzss11
    ncgr = lz11(get("sprite8.ncgr"))
    assert bytes(nlzss11.decompress(ncgr)) == get("sprite8.ncgr")

    members = {
        "sprite8.nclr.lz": ndspy.lz10.compress(get("sprite8.nclr")),
        "sprite8.ncgr.lz": ncgr,
        "sprite.nscr": get("sprite.nscr"),
        "sprite4.nclr": get("sprite4.nclr"),
        "sprite4.ncgr": get("sprite4.ncgr"),
        "model.nsbmd": get("model.nsbmd"),
        "textures.nsbtx": get("textures.nsbtx"),
        "runs.rle": get("runs.rle"),
        "small.huff8": get("small.huff8"),
    }
    names = ndspy.fnt.Folder(files=list(members), firstID=0)
    narc = ndspy.narc.NARC.fromFilesAndNames(list(members.values()), names).save()
    assert ndspy.narc.NARC(narc).files == list(members.values())

    sdat = ndspy.soundArchive.SDAT()
    sdat.waveArchives = [("WAVE_FIXTURE", ndspy.soundWaveArchive.SWAR(get("waves.swar")))]
    sound = sdat.save()
    held = ndspy.soundArchive.SDAT(sound).waveArchives[0][1].save()[0]
    assert held == get("waves.swar")

    rom = ndspy.rom.NintendoDSRom()
    rom.name, rom.idCode = b"NESTED", b"TSTN"
    rom.arm9 = bytes(ndspy.codeCompression.compress(get("plain.bin")))
    assert ndspy.codeCompression.decompress(rom.arm9) == get("plain.bin")
    rom.files = [narc, sound]
    rom.filenames = ndspy.fnt.Folder(
        folders=[("data", ndspy.fnt.Folder(files=["graphics.narc"], firstID=0)),
                 ("sound", ndspy.fnt.Folder(files=["sound.sdat"], firstID=1))],
        firstID=2)
    data = save("nested.nds", rom.save())
    back = ndspy.rom.NintendoDSRom(data)
    assert back.getFileByName("data/graphics.narc") == narc
    assert back.getFileByName("sound/sound.sdat") == sound and back.arm9 == rom.arm9


nested_ds_fixture()


def nested_3ds_fixtures():
    import hashlib, io
    from struct import pack

    import ndspy.codeCompression, oead

    get = lambda name: (OUT / name).read_bytes()
    writer = oead.SarcWriter(endian=oead.Endianness.Little)
    writer.files["data/forms.lz11"] = get("forms.lz11")
    writer.files["data/etc1.blocks"] = get("etc1.blocks")[:64]
    sarc = bytes(writer.write()[1])
    assert bytes(oead.Sarc(sarc).get_file("data/forms.lz11").data) == get("forms.lz11")

    code = bytes(ndspy.codeCompression.compress(get("plain.bin")))
    table, hashes, body = bytearray(0xA0), bytearray(0x140), b""
    for i, (name, content) in enumerate(((".code", code), ("icon", get("test.smdh")))):
        table[i * 16 : i * 16 + 16] = name.encode().ljust(8, b"\0") + pack("<II", len(body), len(content))
        hashes[(9 - i) * 32 : (10 - i) * 32] = hashlib.sha256(content).digest()
        body += pad(content, 0x200)
    exefs = bytes(table) + bytes(0x20) + bytes(hashes) + body

    # A RomFS with every file in the root.
    inside = {"archive.sarc": sarc, "music.bcstm": get("whole.bcstm")}
    none = 0xFFFFFFFF
    entries, data, starts = [], b"", []
    at = 0x18
    for name in inside:
        starts.append(at)
        at += 0x20 + len(pad(name.encode("utf-16le"), 4))
    for i, (name, content) in enumerate(inside.items()):
        raw = name.encode("utf-16le")
        data = pad(data, 16)
        after = starts[i + 1] if i + 1 < len(inside) else none
        entries.append(pack("<IIQQII", 0, after, len(data), len(content), none, len(raw)) + pad(raw, 4))
        data += content
    files = b"".join(entries)
    root = pack("<6I", 0, none, none, starts[0], none, 0)
    bucket = pack("<3I", none, none, none)
    header, at = [0x28], 0x28
    for table in (bucket, root, bucket, files):
        header += [at, len(table)]
        at += len(table)
    start = (at + 15) // 16 * 16
    level3 = pack("<10I", *header, start) + bucket + root + bucket + files
    level3 += bytes(start - at) + data
    ivfc = b"IVFC" + pack("<II", 0x10000, 0x20) + pack("<QQII", 0, 0x20, 12, 0) * 2
    ivfc += pack("<QQII", 0, len(level3), 12, 0) + pack("<II", 0x5C, 0)
    romfs = pad(ivfc.ljust(0x1000, b"\0") + level3, 0x200)

    exheader = bytearray(0x800)
    exheader[0xD] = 1  # the code is compressed
    cxi = ncch(PROGRAM, bytes(exheader), exefs, romfs)

    def unpacked(data):
        with read_ncch(data) as r:
            assert r.exefs.open("icon").read() == get("test.smdh")
            assert r.exefs.icon.names["English"].short_desc == "English"
            r.exefs.decompress_code()
            assert r.exefs.open(".code-decompressed").read() == get("plain.bin")
            for name, content in inside.items():
                assert r.romfs.open("/" + name).read() == content

    title = cia("nested.cia", 0x10004, [(0, 0, 0, cxi)], {0})
    (OUT / "nested.cia.fields").unlink()  # the sections are covered by test.cia
    class NoKeys(CryptoEngine):
        def load_from_ticket(self, ticket):
            assert ticket[:4] == b"TTTT"

    with CIAReader(io.BytesIO(title), crypto=NoKeys(setup_b9_keys=False), load_contents=False) as r:
        with r.open_raw_section(0) as f:
            unpacked(f.read())
    cartridge = save("nested.cci", ncsd({0: cxi}))
    with CCIReader(io.BytesIO(cartridge), load_contents=False) as r:
        with r.open_raw_section(0) as f:
            unpacked(f.read())


nested_3ds_fixtures()
