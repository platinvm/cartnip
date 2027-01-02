#!/usr/bin/env python3
"""Writes what the tests of real ROMs expect: crates/base/cartnip/tests/roms/expected.txt.

    pip install ndspy==4.2.0 pyctr==0.7.6
    python3 tools/rom_digests.py FOLDER [--listings OUT]

FOLDER holds the ROMs (.nds, .gba, .gb, .gbc, and decrypted .3ds or .cci). ROMs that are already in the
file and not in the folder keep their lines. Only digests are written, never anything of a game.

ndspy reads the DS ROMs and every LZ10 file, and pyctr the 3DS ones. The headers of Game Boy and GBA
ROMs, and the save libraries of the latter, are read here, as no installed library does. The lines are
those that crates/base/cartnip/tests/roms/listings.rs writes from our crates. --listings also writes them
out, to compare with those of a test that fails: they have names and digests, so do not commit them.
"""
import argparse
import collections
import hashlib
import pathlib
import re
import struct
from multiprocessing import Pool

import ndspy.code
import ndspy.codeCompression
import ndspy.lz10
import ndspy.narc
import ndspy.rom
import ndspy.soundArchive

EXPECTED = pathlib.Path(__file__).parent.parent / "crates/base/cartnip/tests/roms/expected.txt"
HEAD = """\
# Written by tools/rom_digests.py. Each ROM (name, platform, size, SHA-256), and under it the SHA-256 of
# each listing of what is in it, from ndspy 4.2.0 and pyctr 0.7.6.
"""
LANGUAGES = "Japanese English French German Italian Spanish Chinese Korean".split()

sha256 = lambda data: hashlib.sha256(data).hexdigest()
digest = lambda data: f"{len(data)}\t{sha256(data)}"
text = lambda data: data.decode("utf-8", "replace")
until_zero = lambda data: data.split(b"\0")[0]
u16 = lambda data, at: struct.unpack_from("<H", data, at)[0]
u32 = lambda data, at: struct.unpack_from("<I", data, at)[0]


class Raw:
    """Stands for ndspy's SSEQ and so on, and keeps the bytes that ndspy gives them."""

    def __init__(self, file, *args, **kwargs):
        self.file = bytes(file)


for module, name in [("soundSequence", "SSEQ"), ("soundSequenceArchive", "SSAR"), ("soundBank", "SBNK"),
                     ("soundWaveArchive", "SWAR"), ("soundStream", "STRM")]:
    setattr(getattr(ndspy.soundArchive, module), name, Raw)


class Strict(bytearray):
    """A match from before the start of the output is an error. ndspy would read from the end instead."""

    def __getitem__(self, index):
        if index < 0:
            raise IndexError(index)
        return super().__getitem__(index)


ndspy.lz10.bytearray = Strict


def lz10(data):
    """What ndspy makes of a file, or None if it is not LZ10."""
    if u32(data, 0) >> 8 > len(data) * 9:
        return None
    try:
        return ndspy.lz10.decompress(data)
    except (IndexError, struct.error):
        return None


def gb(rom, out, pool):
    cgb = rom[0x143]
    # A colour game has its flag in what was the last byte of the title.
    out["header"] += [f"title\t{text(until_zero(rom[0x134:0x143 if cgb in (0x80, 0xC0) else 0x144]))}"]
    for name, at in [("cgb", 0x143), ("sgb", 0x146), ("cartridge", 0x147), ("rom", 0x148), ("ram", 0x149),
                     ("licensee", 0x14B), ("version", 0x14C), ("checksum", 0x14D)]:
        out["header"].append(f"{name}\t{rom[at]}")
    out["header"].append(f"global checksum\t{rom[0x14E] << 8 | rom[0x14F]}")


def gba(rom, out, pool):
    out["header"] += [f"title\t{text(until_zero(rom[0xA0:0xAC]))}", f"code\t{text(rom[0xAC:0xB0])}",
                      f"maker\t{text(rom[0xB0:0xB2])}", f"version\t{rom[0xBC]}"]
    for m in re.finditer(rb"(?:EEPROM|SRAM_F|SRAM|FLASH512|FLASH1M|FLASH)_V\d{3}", rom):
        out["save"].append(f"{text(m[0])}\t{m.start()}")
    out["save"].append(f"clock\t{str(bool(re.search(rb'SIIRTC_V[0-9]{3}', rom))).lower()}")
    words = struct.unpack(f"<{len(rom) // 4}I", rom)
    targets = sorted({w - 0x08000000 for w in words if 0x08000000 <= w < 0x08000000 + len(rom) and w % 4 == 0})
    blocks = []
    for at in targets:
        size = words[at // 4] >> 8
        if rom[at] == 0x10 and 0x400 <= size <= 0x40000 and size % 0x20 == 0:
            blocks.append((at, rom[at:at + 4 + size + size // 8 + 1]))
    for (at, _), plain in zip(blocks, pool.imap(lz10, [b for _, b in blocks], 16)):
        if plain is not None:
            out["lz10"].append(f"{at}\t{digest(plain)}")


def names(folder, path=""):
    for i, name in enumerate(folder.files):
        yield path + name, folder.firstID + i
    for name, inner in folder.folders:
        yield from names(inner, path + name + "/")


def nds(data, out, pool):
    rom = ndspy.rom.NintendoDSRom(data)
    out["header"] += [f"title\t{text(bytes(rom.name))}", f"code\t{text(bytes(rom.idCode))}",
                      f"maker\t{text(bytes(rom.developerCode))}", f"unit\t{data[0x12]}", f"version\t{rom.version}"]
    for cpu, at, entry, ram, table in [
        ("arm9", 0x20, rom.arm9EntryAddress, rom.arm9RamAddress, rom.arm9OverlayTable),
        ("arm7", 0x30, rom.arm7EntryAddress, rom.arm7RamAddress, rom.arm7OverlayTable),
    ]:
        # ndspy adds what follows the ARM9 program, so this is by the offset and size in the header.
        program = data[u32(data, at):][:u32(data, at + 12)]
        out["programs"].append(f"{cpu}\t{entry}\t{ram}\t{digest(program)}")
        packed = []
        for i, o in ndspy.code.loadOverlayTable(table, lambda *_: b"").items():
            out["programs"].append(f"{cpu} overlay\t{i}\t{o.ramAddress}\t{o.ramSize}\t{o.bssSize}\t{o.fileID}\t"
                                   f"{str(o.compressed).lower()}")
            if o.compressed:
                packed.append((i, bytes(rom.files[o.fileID])))
        for (i, _), plain in zip(packed, pool.imap(ndspy.codeCompression.decompress, [p for _, p in packed])):
            out["blz"].append(f"{cpu} overlay\t{i}\t{digest(plain)}")
    banner = rom.iconBanner
    if banner:
        out["banner"].append(f"icon\t{digest(banner[0x20:0x220])}\t{digest(banner[0x220:0x240])}")
        version = u16(banner, 0)
        for i in range(6 + (version >= 2) + (version >= 3)):
            title = banner[0x240 + i * 0x100:][:0x100].decode("utf-16le", "replace").split("\0")[0]
            out["banner"].append(f"{LANGUAGES[i]}\t{title}")
    out["names"] += [f"{path}\t{i}" for path, i in names(rom.filenames)]
    packed = []
    for i, file in enumerate(rom.files):
        out["files"].append(f"{i}\t{digest(file)}")
        inside(str(i), bytes(file), out, packed)
    while packed:  # what comes out can hold more
        todo, packed = packed, []
        for (path, _), plain in zip(todo, pool.imap(lz10, [d for _, d in todo], 64)):
            if plain is not None:
                out["lz10"].append(f"{path}\t{digest(plain)}")
                if plain[:4] in (b"NARC", b"SDAT"):
                    inside(path + ">", plain, out, packed)


def inside(path, data, out, packed):
    if data[:4] == b"NARC":
        narc = ndspy.narc.NARC(data)
        out["narc"].append(f"{path}\t{len(narc.files)}")
        out["narc"] += [f"{path}:{i}\t{name}" for name, i in names(narc.filenames)]
        for i, file in enumerate(narc.files):
            out["narc"].append(f"{path}:{i}\t{digest(file)}")
            inside(f"{path}:{i}", bytes(file), out, packed)
    if data[:4] == b"SDAT":
        sdat = ndspy.soundArchive.SDAT(data)
        for kind, entries in {0: sdat.sequences, 1: sdat.sequenceArchives, 2: sdat.banks, 3: sdat.waveArchives,
                              7: sdat.streams}.items():
            for i, (name, entry) in enumerate(entries):
                file = "-" if entry is None else digest(entry.file)
                out["sdat"].append(f"{path}\t{kind}\t{i}\t{name or '-'}\t{file}")
    if data[:1] == b"\x10" and len(data) >= 4 and data[1:4] != bytes(3):
        packed.append((path, data))


def ctr(path, out, pool):
    from pyctr.crypto.engine import CryptoEngine
    from pyctr.type.cci import CCIReader
    from pyctr.type.exefs import decompress_code
    from pyctr.type.ncch import NCCHReader

    engine = CryptoEngine(setup_b9_keys=False)
    engine.key_x = collections.defaultdict(int, engine.key_x)  # nothing is encrypted

    def files(romfs, folder, index):
        for name in romfs.get_info_from_path(folder or "/").contents:
            path = f"{folder}/{name}"
            info = romfs.get_info_from_path(path)
            if info.type == "dir":
                files(romfs, path, index)
            else:
                with romfs.open(path) as f:
                    out["romfs"].append(f"{index}{path}\t{digest(f.read())}")

    with CCIReader(path, load_contents=False) as card:
        out["header"].append(f"media id\t{card.media_id}")
        for index, section in card.sections.items():
            if index < 0:
                continue
            with card.open_raw_section(index) as f:
                ncch = NCCHReader(f, crypto=engine, case_insensitive=False, assume_decrypted=True)
                out["header"].append(f"{int(index)}\t{section.size}\t{ncch.program_id}\t{ncch.product_code}")
                if ncch.exefs:
                    for name, entry in ncch.exefs.entries.items():
                        with ncch.exefs.open(name) as file:
                            data = file.read()
                        out["exefs"].append(f"{int(index)}\t{name}\t{digest(data)}")
                        if name == ".code":
                            plain = decompress_code(data)
                            if plain != data:
                                out["blz"].append(f"{int(index)}\t{digest(plain)}")
                    if ncch.exefs.icon:
                        for i, t in enumerate(ncch.exefs.icon.names.values()):
                            t = (t.short_desc, t.long_desc, t.publisher) if t else ("", "", "")
                            out["smdh"].append("\t".join([str(int(index)), str(i), *t]))
                if ncch.romfs:
                    files(ncch.romfs, "", int(index))


PLATFORMS = {".gb": "gb", ".gbc": "gb", ".gba": "gba", ".nds": "nds", ".3ds": "3ds", ".cci": "3ds"}


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("folder", type=pathlib.Path)
    args.add_argument("--listings", type=pathlib.Path)
    args = args.parse_args()

    roms, order = {}, list(dict.fromkeys(PLATFORMS.values()))
    if EXPECTED.exists():
        for block in re.split(r"^(?=rom )", EXPECTED.read_text(encoding="utf-8"), flags=re.M)[1:]:
            roms[block.split()[4]] = block.strip()
    with Pool() as pool:
        for path in sorted(args.folder.iterdir()):
            platform = PLATFORMS.get(path.suffix.lower())
            if platform is None:
                continue
            with open(path, "rb") as f:
                sha = hashlib.file_digest(f, "sha256").hexdigest()
            name = re.sub(r"[^a-z0-9]+", "-", re.sub(r"\(.*?\)", "", path.stem).lower()).strip("-")
            out = collections.defaultdict(list)
            if platform == "3ds":
                ctr(path, out, pool)
            else:
                {"gb": gb, "gba": gba, "nds": nds}[platform](path.read_bytes(), out, pool)
            lines = [f"rom {name} {platform} {path.stat().st_size} {sha}"]
            for listing, found in sorted(out.items()):
                found = "".join(line + "\n" for line in sorted(f.replace("\n", "\\n") for f in found))
                lines.append(f"{listing} {sha256(found.encode())}")
                if args.listings:
                    args.listings.mkdir(parents=True, exist_ok=True)
                    (args.listings / f"{name}.{listing}.txt").write_text(found, encoding="utf-8", newline="\n")
            roms[sha] = "\n".join(lines)
            print(f"{path.name}: {', '.join(f'{len(v)} {k}' for k, v in sorted(out.items()))}")
    blocks = sorted(roms.values(), key=lambda b: (order.index(b.split()[2]), b.split()[1]))
    EXPECTED.write_text(HEAD + "".join(f"\n{b}\n" for b in blocks), encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
