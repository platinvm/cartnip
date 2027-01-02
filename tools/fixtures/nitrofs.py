"""DS file system: NARC and ROM."""

import random
from struct import pack

import ndspy.codeCompression
import ndspy.fnt
import ndspy.lz10
import ndspy.narc

from .common import OUT, save
from . import ds_graphics  # noqa: F401  (reads files that it writes)


# ndspy writes both and reads them back. `*.files` holds the files ndspy found (each after its
# length) and `*.paths` the names and ids of its directory tree, one `id path` per line.
import ndspy.rom

fs_rng = random.Random(4)

def lengths(files):
    return b"".join(pack("<I", len(f)) + f for f in files)


def paths(folder, prefix=""):
    """(id, path) of every file. ndspy's model gives each file of a folder the next id."""
    found = [(folder.firstID + i, prefix + name) for i, name in enumerate(folder.files)]
    for name, sub in folder.folders:
        found += paths(sub, prefix + name + "/")
    return sorted(found)


def save_paths(name, folder):
    found = paths(folder)
    for id, path in found:
        assert folder.idOf(path) == id and folder.filenameOf(id) == path
    save(name, "".join(f"{id} {path}\n" for id, path in found).encode())


# A tree with a directory in a directory, an empty directory and 10 files in one of them.
tree = ndspy.fnt.Folder(files=["a.bin", "b.bin"], firstID=0)
deep = ndspy.fnt.Folder(files=["x"], firstID=2)
deep.folders.append(("leaf", ndspy.fnt.Folder(files=["y.txt", "z"], firstID=3)))
tree.folders.append(("deep", deep))
tree.folders.append(("empty", ndspy.fnt.Folder(firstID=5)))
tree.folders.append(("many", ndspy.fnt.Folder(files=[f"f{i}" for i in range(10)], firstID=5)))
ndspy.fnt.load(ndspy.fnt.save(tree))  # reads its own output
save("tree.fnt", ndspy.fnt.save(tree))
save_paths("tree.paths", tree)

named_files = [(OUT / "sprite4.nclr").read_bytes(), ndspy.lz10.compress(b"tiles" * 9), b"hello", b"", b"tail"]
names = ndspy.fnt.Folder(files=["sprite.nclr", "sprite.ncgr.lz"], firstID=0)
names.folders.append(("sub", ndspy.fnt.Folder(files=["text.txt", "empty", "last"], firstID=2)))
narc = save("named.narc", ndspy.narc.NARC.fromFilesAndNames(named_files, names).save())
assert ndspy.narc.NARC(narc).files == named_files
save("named.files", lengths(named_files))
save_paths("named.paths", names)

# An ARM9 program with a footer and overlays as the ROM format allows, a banner of the newest DS
# version with all eight titles, and files in several directories.
rom = ndspy.rom.NintendoDSRom()
rom.name, rom.idCode, rom.developerCode, rom.version = b"FIXTURE ROM", b"TSTE", b"01", 2
rom.arm9 = bytes(fs_rng.randrange(256) for _ in range(100))
rom.arm7 = bytes(fs_rng.randrange(256) for _ in range(64))
rom.arm9RamAddress, rom.arm9EntryAddress = 0x0200_0000, 0x0200_0010
rom.arm7RamAddress, rom.arm7EntryAddress = 0x0238_0000, 0x0238_0008
rom.arm9OverlayTable = pack("<8I", 0, 0x0210_0000, 64, 32, 0, 0, 0, 0) + pack("<8I", 1, 0x0220_0000, 16, 0, 0, 0, 1, 0x0100_0001)
rom.arm7OverlayTable = b""
titles = ["日本語", "English\nTitle", "Français", "Deutsch", "Italiano", "Español", "中文", "한국어"]
banner = bytearray(0x1240)
banner[0:2] = pack("<H", 3)
banner[0x20:0x220] = bytes(fs_rng.randrange(256) for _ in range(0x200))
banner[0x220:0x240] = bytes(fs_rng.randrange(256) for _ in range(0x20))
for i, t in enumerate(titles):
    raw = t.encode("utf-16le")
    banner[0x240 + i * 0x100 : 0x240 + i * 0x100 + len(raw)] = raw
rom.iconBanner = bytes(banner)
rom_files = [b"overlay0!" * 8, b"overlay1", named_files[0], narc, b"readme", b""]
rom.files = rom_files
rom.filenames = ndspy.fnt.Folder(files=["sprites.narc"], firstID=3)
rom.filenames.folders.append(("docs", ndspy.fnt.Folder(files=["readme.txt", "empty.txt"], firstID=4)))
rom.filenames.folders.append(("data", ndspy.fnt.Folder(folders=[("nested", ndspy.fnt.Folder(files=["n.bin"], firstID=2))], firstID=6)))
data = save("test.nds", rom.save())
back = ndspy.rom.NintendoDSRom(data)
assert back.files == rom_files and back.arm9 == rom.arm9 and back.arm7 == rom.arm7
assert back.arm9OverlayTable == rom.arm9OverlayTable and back.iconBanner == rom.iconBanner
save("test.files", lengths(rom_files))
save_paths("test.paths", rom.filenames)
save("test.arm9", rom.arm9)
save("test.arm7", rom.arm7)
save("test.banner", rom.iconBanner)
import ndspy.code
overlays = ndspy.code.loadOverlayTable(
    back.arm9OverlayTable, lambda ov, file: ndspy.codeCompression.compress(b"x" * 8), None
)
overlay_lines = [
    f"overlay {i} {o.ramAddress:#x} {o.ramSize} {o.bssSize} {o.fileID} {int(o.compressed)}"
    for i, o in overlays.items()
]
save("test.fields", "\n".join(overlay_lines + [
    f"name {back.name.decode()}", f"code {back.idCode.decode()}", f"maker {back.developerCode.decode()}",
    f"unit {back.unitCode}", f"version {back.version}",
    f"arm9_entry {back.arm9EntryAddress:#x}", f"arm9_ram {back.arm9RamAddress:#x}",
    f"arm7_entry {back.arm7EntryAddress:#x}", f"arm7_ram {back.arm7RamAddress:#x}",
]).encode() + b"\n")
