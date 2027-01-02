"""Writes testdata. Everything in it is synthetic: no game data is involved.

An independent implementation writes each file, or has to read back what this script wrote, so the
Rust tests do not just agree with themselves.

    pip install ndspy==4.2.0 nlzss11==1.10 texture2ddecoder==1.0.6 audioop-lts==0.3.1 oead==1.3.0 pyctr==0.7.6
"""
import pathlib, random, shutil, subprocess, tempfile
from struct import pack

import ndspy.color, ndspy.fnt, ndspy.graphics2D as g2, ndspy.lz10, ndspy.narc

OUT = pathlib.Path(__file__).parent.parent / "testdata"
OUT.mkdir(parents=True, exist_ok=True)
rng = random.Random(1)


def save(name, data):
    (OUT / name).write_bytes(data)
    return bytes(data)


# --- LZ10 --------------------------------------------------------------------------------------
def lz10(name, data):
    save(name + ".bin", data)
    packed = save(name + ".lz10", ndspy.lz10.compress(data))
    assert ndspy.lz10.decompress(packed) == data


# Repeated words give matches at many distances, and the long run gives overlapping ones.
words = [bytes(rng.randrange(256) for _ in range(rng.randrange(1, 9))) for _ in range(40)]
lz10("plain", b"".join(rng.choice(words) for _ in range(1500)) + b"\7" * 5000 + b"end")
# Nothing to match: all literals.
lz10("noise", bytes(rng.randrange(256) for _ in range(300)))
# A match at the largest distance, 4096.
far = bytes(rng.randrange(256) for _ in range(4096))
lz10("far", far + far + b"x")


# The headers quoted in cartnip-cx-common's tests.
assert ndspy.lz10.compress(bytes(1))[:6].hex() == "100100000000"
assert ndspy.lz10.compress(bytes(0xFF_FFFF))[:6].hex() == "10ffffff1f00"


# --- LZ11 --------------------------------------------------------------------------------------
import nlzss11


def lz11_stream(tokens, size, extended=False):
    """Writes LZ11 by hand: ("lit", byte) and ("copy", length, distance) tokens. Returns the block
    and the output it describes. nlzss11 only ever writes matches of up to 3 bytes of header, so this
    is the only way to get all three forms."""
    out, body = bytearray(), bytearray()
    for start in range(0, len(tokens), 8):
        group = tokens[start:start + 8]
        flags, chunk = 0, bytearray()
        for i, t in enumerate(group):
            if t[0] == "lit":
                chunk.append(t[1])
                out.append(t[1])
                continue
            flags |= 0x80 >> i
            _, n, d = t
            assert 3 <= n <= 0x10110 and 1 <= d <= 4096 and d <= len(out)
            if n <= 0x10:
                chunk += bytes([(n - 1) << 4 | (d - 1) >> 8, (d - 1) & 255])
            elif n <= 0x110:
                n -= 0x11
                chunk += bytes([n >> 4, (n & 15) << 4 | (d - 1) >> 8, (d - 1) & 255])
            else:
                n -= 0x111
                chunk += bytes([0x10 | n >> 12, n >> 4 & 255, (n & 15) << 4 | (d - 1) >> 8, (d - 1) & 255])
            for _ in range(t[1]):
                out.append(out[-d])
        body.append(flags)
        body += chunk
    assert len(out) == size
    head = bytes([0x11]) + (b"\0\0\0" + size.to_bytes(4, "little") if extended else size.to_bytes(3, "little"))
    block = bytes(head + body)
    assert bytes(nlzss11.decompress(block)) == bytes(out)  # the independent reader agrees
    return block, bytes(out)


# Every form at its smallest and largest length (the longest match is in long.lz11), distances 1 to 4096.
tokens = [("lit", rng.randrange(256)) for _ in range(4096)]
for n, d in [(3, 1), (16, 4096), (0x11, 5), (0x110, 4096), (0x111, 1), (0x111, 4096),
             (0x112, 17), (0x800, 4000), (5, 2), (0x10, 3)]:
    tokens.append(("copy", n, d))
for _ in range(60):
    n = rng.choice([3, 4, 16, 17, 100, 0x110, 0x111, 500])
    tokens.append(("copy", n, rng.randrange(1, 4097)))
    tokens.extend(("lit", rng.randrange(256)) for _ in range(rng.randrange(3)))
size = sum(1 if t[0] == "lit" else t[1] for t in tokens)
block, data = lz11_stream(tokens, size)
save("forms.lz11", block)
save("forms.bin", data)

# 16 MiB and one byte of the same letter, with the extended size, in under 1 KiB.
total = 0x100_0001
tokens, left = [("lit", ord("a"))], total - 1
while left:
    n = min(left, 0x10110)
    if left - n and left - n < 3:
        n -= 3
    tokens.append(("copy", n, 1))
    left -= n
block, data = lz11_stream(tokens, total, extended=True)
assert data == b"a" * total
save("long.lz11", block)

# What nlzss11 itself writes: text-like data, and data that does not compress.
plain = (OUT / "plain.bin").read_bytes()
for name, data in [("plain", plain), ("noise", (OUT / "noise.bin").read_bytes())]:
    packed = save(name + ".lz11", bytes(nlzss11.compress(data)))
    assert packed[0] == 0x11 and bytes(nlzss11.decompress(packed)) == data

assert bytes(nlzss11.compress(bytes(0xFF_FFFF)))[:6].hex() == "11ffffff3f00"
assert bytes(nlzss11.compress(bytes(0x100_0000)))[:9].hex() == "11000000000000013f"
assert bytes(nlzss11.compress(bytes(0x100_0001)))[:9].hex() == "11000000010000013f"


# --- Huffman -----------------------------------------------------------------------------------
def huffman(data, bits):
    """No Python package writes this, so this is an encoder of our own, separate from the Rust
    decoder. The reader that agrees with it is the one in mGBA, see the pull request."""
    syms = list(data) if bits == 8 else [n for b in data for n in (b & 15, b >> 4)]
    heap = sorted((syms.count(s), i, s) for i, s in enumerate(sorted(set(syms))))
    uid = 1000
    while len(heap) > 1:
        a, b = heap.pop(0), heap.pop(0)
        uid += 1
        heap.append((a[0] + b[0], uid, (a[2], b[2])))
        heap.sort()
    # Breadth first keeps child offsets within 6 bits for small alphabets.
    table, codes, queue = [0, None], {}, [(1, heap[0][2], "")]
    while queue:
        at, node, code = queue.pop(0)
        pair = len(table)
        table += [None, None]
        flags = 0
        for bit, child in enumerate(node):
            if isinstance(child, tuple):
                queue.append((pair + bit, child, code + str(bit)))
            else:
                flags |= 0x80 >> bit
                table[pair + bit] = child
                codes[child] = code + str(bit)
        offset = (pair - (at & ~1)) // 2 - 1
        assert offset < 64
        table[at] = flags | offset
    while len(table) % 4:
        table.append(0)
    table[0] = len(table) // 2 - 1
    stream = "".join(codes[s] for s in syms)
    stream += "0" * (-len(stream) % 32)
    body = b"".join(pack("<I", int(stream[i : i + 32], 2)) for i in range(0, len(stream), 32))
    return pack("<I", 0x20 | bits | len(data) << 8) + bytes(table) + body


small = save("small.bin", bytes(rng.choice(b"aaaaabbbcdefghij") for _ in range(3000)))
save("small.huff8", huffman(small, 8))
save("small.huff4", huffman(small, 4))


# --- RLE ---------------------------------------------------------------------------------------
def rle(tokens):
    """("lit", bytes) of 1 to 128 bytes and ("run", n, byte) with n from 3 to 130. No Python package
    writes this, so this is a writer of our own; mGBA's BIOS decoder is the independent reader."""
    out, body = bytearray(), bytearray()
    for t in tokens:
        if t[0] == "lit":
            assert 1 <= len(t[1]) <= 128
            body += bytes([len(t[1]) - 1]) + t[1]
            out += t[1]
        else:
            assert 3 <= t[1] <= 130
            body += bytes([0x80 | t[1] - 3, t[2]])
            out += bytes([t[2]]) * t[1]
    return pack("<I", 0x30 | len(out) << 8) + bytes(body), bytes(out)


def rle_greedy(data):
    tokens, lit, i = [], bytearray(), 0
    while i < len(data):
        n = 1
        while i + n < len(data) and data[i + n] == data[i] and n < 130:
            n += 1
        if n >= 3:
            for _ in range(0, len(lit), 128):
                tokens.append(("lit", bytes(lit[:128])))
                lit = lit[128:]
            tokens.append(("run", n, data[i]))
            i += n
        else:
            lit.append(data[i])
            i += 1
    while lit:
        tokens.append(("lit", bytes(lit[:128])))
        lit = lit[128:]
    return tokens


for name in ["plain", "noise"]:
    data = (OUT / (name + ".bin")).read_bytes()
    block, back = rle(rle_greedy(data))
    assert back == data
    save(name + ".rle", block)

# Every length of run (3 to 130) and of literals (1 to 128), one after the other.
tokens = []
for n in range(3, 131):
    tokens.append(("run", n, rng.randrange(256)))
    tokens.append(("lit", bytes(rng.randrange(256) for _ in range(131 - n))))
block, data = rle(tokens)
save("runs.rle", block)
save("runs.bin", data)


# --- Backwards LZ ------------------------------------------------------------------------------
import ndspy.codeCompression
from pyctr.type.exefs import decompress_code


def blz(name, data, prefix=b""):
    """Compresses with ndspy and checks that ndspy and pyctr read it back."""
    packed = prefix + ndspy.codeCompression.compress(data)
    save(name + ".blz", packed)
    if packed[-4:] == bytes(4):
        # Stored as it is, footer included: that is what ndspy returns. pyctr has no such case.
        assert ndspy.codeCompression.decompress(packed) == packed
    else:
        assert ndspy.codeCompression.decompress(packed) == prefix + data
        assert decompress_code(packed) == prefix + data  # pyctr, for 3DS .code


blz("plain", (OUT / "plain.bin").read_bytes())
blz("far", (OUT / "far.bin").read_bytes())
blz("zeros", bytes(5000))
# Part of the file is not compressed: ndspy leaves the beginning as it is.
blz("prefix", (OUT / "plain.bin").read_bytes(), bytes(rng.randrange(256) for _ in range(100)))
# Data that does not compress: ndspy writes it with a footer that says so.
blz("noise", (OUT / "noise.bin").read_bytes())


# --- BGR555 --------------------------------------------------------------------------------------
# Random colours, bit 15 included (it is not part of the colour), and the edges. ndspy expands
# them to 8 bits per channel.
colors = [0, 0x1F, 0x3E0, 0x7C00, 0x7FFF, 0x8000, 0xFFFF] + [rng.randrange(0x10000) for _ in range(1000)]
save("colors.pal", b"".join(pack("<H", c) for c in colors))
save("colors.rgb", b"".join(bytes(ndspy.color.unpack255(c)[:3]) for c in colors))


# --- Tiles ---------------------------------------------------------------------------------------
# 12 random tiles at each depth, and what ndspy makes of them: the indices, and the image of 4 (or 3)
# tiles per row in RGBA, where index 0 is transparent. The palette is 256 random colours.
pal256 = [rng.randrange(0x8000) for _ in range(256)]
rgb256 = [tuple(ndspy.color.unpack(c))[:3] for c in pal256]
save("palette256.pal", b"".join(pack("<H", c) for c in pal256))
for name, fmt, size, width in (("tiles4", g2.ImageFormat.I4, 32, 4), ("tiles8", g2.ImageFormat.I8, 64, 3)):
    raw = save(name + ".bin", bytes(rng.randrange(256) for _ in range(size * 12)))
    parsed = g2.loadImageTiles(raw, fmt)
    save(name + ".indices", bytes(p for t in parsed for p in t.pixels))
    colors = [(r, g, b, 1) for r, g, b in rgb256]
    image = g2.renderImageTiles(parsed, colors, 0, width)
    save(name + ".rgba", b"".join(bytes(ndspy.color.convert(c, ndspy.color.ColorFormat.TUPLE_RGB5A1, ndspy.color.ColorFormat.TUPLE_RGBA255)) for c in image))

# Map entries with every combination of flips and palettes. Tile 0 holds the indices 0 to 63, so what
# ndspy does to it shows where each pixel went. Each entry: tile, flip x, flip y, palette.
entries = [rng.randrange(0x10000) for _ in range(128)]
save("map.bin", b"".join(pack("<H", e) for e in entries))
fields, flipped = b"", b""
ramp = g2.loadImageTiles(bytes(range(64)), g2.ImageFormat.I8)
identity = [(i % 256, 0, 0, 1) for i in range(4096)]  # r5 is not wide enough, ndspy does not check
for e in entries:
    t = g2.TilemapTile(e)
    fields += pack("<HBBB", t.tileNum, t.hFlip, t.vFlip, t.paletteNum)
    flipped += bytes(px[0] for px in t.renderSingle(ramp[0], identity))
save("map.fields", fields)
save("map.flipped", flipped)


# --- Nitro sections ----------------------------------------------------------------------------
# A NARC has the 16-byte header and tagged sections (BTAF, BTNF, GMIF) that NCLR and the other DS
# graphics files have. ndspy writes it and reads it back; `nitro.files` holds what it found inside,
# each file after its length.
narc_files = [b"first", b"", bytes(rng.randrange(256) for _ in range(77)), b"last!"]
names = ndspy.fnt.Folder(files=["a", "b", "c", "d"], firstID=0)
narc = save("nitro.narc", ndspy.narc.NARC.fromFilesAndNames(narc_files, names).save())
assert ndspy.narc.NARC(narc).files == narc_files
save("nitro.files", b"".join(pack("<I", len(f)) + f for f in narc_files))


# --- DS graphics: NCLR, NCGR, NSCR ---------------------------------------------------------------
# Our own code writes the headers, because ndspy has no reader or writer for these files. What
# ndspy decides is the content: the colours (`unpack255`), the tile pixels (`loadImageTiles`, the
# `tiles*.indices` above) and the map entries (`TilemapTile`, the `map.fields` above).
def nitro(magic, *sections):
    body = b"".join(tag + pack("<I", len(d) + 8) + d for tag, d in sections)
    return magic + pack("<HHIHH", 0xFEFF, 0x100, 16 + len(body), 16, len(sections)) + body


def nclr(code, pal):
    data = b"".join(pack("<H", c) for c in pal)
    return nitro(b"RLCN", (b"TTLP", pack("<IIII", code, 0, len(data), 16) + data))


save("sprite4.nclr", nclr(3, pal256[:32]))  # two palettes of 16
save("sprite8.nclr", nclr(4, pal256))
save("sprite4.rgb", b"".join(bytes(ndspy.color.unpack255(c)[:3]) for c in pal256[:32]))
save("sprite8.rgb", b"".join(bytes(ndspy.color.unpack255(c)[:3]) for c in pal256))

for name, code, width in (("4", 3, 4), ("8", 4, 3)):
    raw = (OUT / f"tiles{name}.bin").read_bytes()
    head = pack("<HHIIIII", 12 // width, width, code, 0, 0, len(raw), 0x18)
    save(f"sprite{name}.ncgr", nitro(b"RGCN", (b"RAHC", head + raw)))

map_raw = (OUT / "map.bin").read_bytes()
save("sprite.nscr", nitro(b"RCSN", (b"NRCS", pack("<HHHHI", 256, 256, 0, 0, len(map_raw)) + map_raw)))


# --- GBA -----------------------------------------------------------------------------------------
# gbafix from devkitPro/gba-tools (commit 054d507, built with `gcc gbafix.c -o gbafix`) writes the
# header: it sets the fixed byte and the checksum, and the title, game code, maker code and version
# given to it. Sixteen random headers, for which what went in and the checksum that came out are
# written next to them: 12 bytes of title, 4 of game code, 2 of maker code, version, checksum.
# The logo gbafix writes is zeroed, as nothing reads it.
gbafix = shutil.which("gbafix")
assert gbafix, "gbafix is needed for the GBA fixtures, see above"
chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 _"
headers, fields = b"", b""
for _ in range(16):
    title = "".join(rng.choice(chars) for _ in range(rng.randrange(1, 13))).strip() or "X"
    code = "".join(rng.choice(chars[:36]) for _ in range(4))
    maker = "".join(rng.choice(chars[:36]) for _ in range(2))
    version = rng.randrange(256)
    with tempfile.TemporaryDirectory() as tmp:
        rom = pathlib.Path(tmp) / "rom.gba"
        rom.write_bytes(bytes(rng.randrange(256) for _ in range(0xC0)))
        subprocess.run([gbafix, rom, "-t" + title, "-c" + code, "-m" + maker, "-r" + str(version)],
                       check=True, capture_output=True)
        header = bytearray(rom.read_bytes())
    header[4:0xA0] = bytes(0x9C)
    assert header[0xB2] == 0x96 and header[0xA0:0xA0 + len(title)] == title.encode()
    headers += header
    fields += title.encode().ljust(12, b"\0") + (code + maker).encode() + bytes([version, header[0xBD]])
save("gba_headers.bin", headers)
save("gba_headers.fields", fields)

# A ROM of 15 KB: the first header, a table of pointers in three mirrors of the cartridge (and a few
# words that lead nowhere), and four compressed blocks, each at a multiple of 4 and followed by
# zeros. `gba.layout` lists what is where: offset, pointer to it, and the file it decompresses to.
blocks = [
    ("plain.lz10", "plain.bin", 0x0800_0000),
    ("small.huff8", "small.bin", 0x0A00_0000),
    ("small.huff4", "small.bin", 0x0C00_0000),
    ("runs.rle", "runs.bin", 0x0800_0000),
]
rom = bytearray(headers[:0xC0]) + bytearray(0x40)
layout = ""
for i, (packed, plain, base) in enumerate(blocks):
    offset = len(rom)
    rom[0xC0 + i * 4:0xC4 + i * 4] = pack("<I", base + offset)
    rom += (OUT / packed).read_bytes() + bytes(8)
    rom += bytes(-len(rom) % 4)
    layout += f"{offset:x} {base + offset:08x} {plain}\n"
rom[0xC0 + 16:0xC0 + 28] = pack("<III", 0x0300_0000, 0x0800_0000 + len(rom), 0x0E00_0010)  # not in the ROM
rom[0xC0 + 28:0xC0 + 32] = pack("<I", 0x0801_0000)  # past the end
save("gba.gba", bytes(rom))
save("gba.layout", layout.encode())

# --- ETC1 --------------------------------------------------------------------------------------
import texture2ddecoder

# 1024 random blocks in the standard byte order. Random bits cover both modes, every table, both
# flips and the differential sums that leave the 5-bit range. texture2ddecoder decodes them one
# block wide, so each block is 4 columns of the image.
etc1_rng = random.Random(3)
etc1_blocks = save("etc1.blocks", bytes(etc1_rng.randrange(256) for _ in range(8 * 1024)))
bgra = texture2ddecoder.decode_etc1(etc1_blocks, 4 * 1024, 4)
rgb = bytearray()
for block in range(1024):
    for y in range(4):
        for x in range(4):
            i = (y * 4 * 1024 + block * 4 + x) * 4
            rgb += bytes((bgra[i + 2], bgra[i + 1], bgra[i]))
save("etc1.rgb", rgb)

# --- DS sound: SWAV -----------------------------------------------------------------------------
import audioop
import ndspy.soundWave, ndspy.soundWaveArchive

# audioop decodes IMA ADPCM, and the DS uses the same step table. It clamps to -0x8000 where the DS
# stops at -0x7FFF, and the values differ from there on, so streams end before that happens. The
# DS puts the low nibble first, audioop the high one.
def ds_adpcm(start, index, nibbles):
    data = bytes(a << 4 | b for a, b in zip(nibbles[::2], nibbles[1::2]))
    pcm, _ = audioop.adpcm2lin(data, 2, (start, index))
    samples = [int.from_bytes(pcm[i:i + 2], "little", signed=True) for i in range(0, len(pcm), 2)]
    end = samples.index(-0x8000) if -0x8000 in samples else len(samples)
    end -= end % 2
    data = data[:end // 2]
    ds = pack("<hBB", start, index, 0) + bytes(b >> 4 | (b & 15) << 4 for b in data)
    return ds, b"".join(pack("<h", v) for v in samples[:end])


adpcm_rng = random.Random(5)
# Mostly small steps, so that the stream runs long before it clips.
while True:
    nibbles = [adpcm_rng.choice([0, 1, 2, 3, 8, 9, 10, 11] * 3 + [4, 12, 5, 13, 6, 14, 7, 15]) for _ in range(4000)]
    ds, expected = ds_adpcm(-1200, 30, nibbles)
    if len(expected) >= 1000:
        break
save("adpcm.bin", ds)
save("adpcm.pcm", expected)

pcm = b"".join(pack("<h", int(9000 * ((i * 37 % 200) / 100 - 1))) for i in range(400))
adpcm, _ = audioop.lin2adpcm(pcm, 2, (0, 0))
decoded, _ = audioop.adpcm2lin(adpcm, 2, (0, 0))
save("wave.pcm", decoded)
swapped = bytes(4) + bytes(b >> 4 | (b & 15) << 4 for b in adpcm)
W, T = ndspy.soundWave.SWAV.fromData, ndspy.soundWave.WaveType
waves = [
    W(swapped, waveType=T.ADPCM, sampleRate=16000, loopOffset=1, totalLength=len(swapped) // 4),
    W(pcm, waveType=T.PCM16, isLooped=True, sampleRate=8000, loopOffset=10, totalLength=len(pcm) // 4),
    W(pcm[:300:2], waveType=T.PCM8, isLooped=True, sampleRate=11025, loopOffset=7, totalLength=150 // 4),
]
swar_file = save("waves.swar", ndspy.soundWaveArchive.SWAR.fromWaves(waves).save()[0])
# What ndspy reads back from the archive: type, looped, rate, loop offset, total length.
back = ndspy.soundWaveArchive.SWAR(swar_file)
save("waves.fields", "".join(
    f"{int(w.waveType)} {int(w.isLooped)} {w.sampleRate} {w.loopOffset} {w.totalLength}\n" for w in back.waves
).encode())

# --- DS file system: NARC and ROM ------------------------------------------------------------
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

# --- DS sound: SDAT -----------------------------------------------------------------------------
import ndspy.soundArchive, ndspy.soundBank, ndspy.soundSequence, ndspy.soundSequenceArchive, ndspy.soundStream

# Every kind of entry, some with no name or no file. The sequence archives are there because their
# names have a second offset.
sdat = ndspy.soundArchive.SDAT()
sseq = ndspy.soundSequence.SSEQ()
sseq.events = []
ssar = ndspy.soundSequenceArchive.SSAR()
sdat.sequences = [("SEQ_TITLE", sseq), (None, None), ("SEQ_B", sseq)]
sdat.sequenceArchives = [("SSAR_A", ssar), ("SSAR_B", ssar)]
sdat.banks = [(None, ndspy.soundBank.SBNK())]
waves_swar = ndspy.soundWaveArchive.SWAR(swar_file)
sdat.waveArchives = [("WAVE_A", waves_swar), (None, None), ("WAVE_B", waves_swar)]
sdat.streams = [("STRM_A", ndspy.soundStream.STRM())]
sound = save("sound.sdat", sdat.save())
# What ndspy reads back: our kind number (as in the SDAT), the index, the name and the file's tag.
read = ndspy.soundArchive.SDAT(sound)
kinds = {0: read.sequences, 1: read.sequenceArchives, 2: read.banks, 3: read.waveArchives, 7: read.streams}
tags = {0: "SSEQ", 1: "SSAR", 2: "SBNK", 3: "SWAR", 7: "STRM"}
save("sound.fields", "".join(
    f"{kind} {i} {name or '-'} {'-' if item is None else tags[kind]}\n"
    for kind, entries in kinds.items() for i, (name, item) in enumerate(entries)
).encode())

# --- NSBTX -------------------------------------------------------------------------------------
import ndspy.texture as tex


def nsbtx_fixtures():
    # Local names, so that other sections of this script are not disturbed.
    ndspy.color.prepareLUTs()  # ndspy's renderers need the colour tables

    # ndspy writes the file, then reads it back and draws every texture. `textures.rgba` is what it
    # drew, as r, g, b and a in 5 bits each (a3 of A3I5 widened to 5 bits by ndspy). `textures.info`
    # lists name, format number, width, height, colour 0 transparent, palette used; then the names of
    # the palettes.
    btx_rng = random.Random(7)
    F, flags = tex.TextureFormat, tex.TextureCoordinatesTransformationMode(0)
    noise = lambda n: bytes(btx_rng.randrange(256) for _ in range(n))
    colors16 = [(btx_rng.randrange(32), btx_rng.randrange(32), btx_rng.randrange(32), 0) for _ in range(256)]
    pal = tex.Palette.fromColors(0, 0, 0, colors16)
    pal_small = tex.Palette.fromColors(0, 0, 0, colors16[100:132])
    # Block modes 0 to 3 at palette offsets that leave room for four colours.
    block_info = b"".join(pack("<H", m << 14 | btx_rng.randrange(60)) for m in (0, 1, 2, 3, 3, 2, 1, 0))
    shapes = [("two", F(2), noise(64), b"", 1, "many_pl"), ("sixteen", F(3), noise(128), b"", 0, "many_pl"),
              ("many", F(4), noise(256), b"", 1, "many_pl"), ("glass.1", F(1), noise(256), b"", 0, "glass"),
              ("smoke", F(6), noise(256), b"", 0, "many_pl"), ("photo", F(7), noise(512), b"", 0, None),
              ("packed", F(5), noise(32), block_info, 0, "many_pl")]
    texs = [(n, tex.Texture.fromFlags(0, 0, 0, 0, 0, 0, 16, 8 if n == "packed" else 16, f, bool(z), flags, 0, d, d2))
            for n, f, d, d2, z, _ in shapes]
    file = save("textures.nsbtx", tex.NSBTX.fromTexturesAndPalettes(
        0, 0, 0, 0, 0, 0, texs, [("many_pl", pal), ("glass", pal_small)]).save())
    back = tex.NSBTX(file)
    # The renderers take packed colours, but a palette read from a file holds unpacked ones.
    palettes = {n: [ndspy.color.pack(*c) for c in p.colors] for n, p in back.palettes}
    rgba, info = b"", ""
    for (name, t), shape in zip(back.textures, shapes):
        assert name == shape[0] and t.format == shape[1]
        pixels = tex.renderTextureData(t.data1, t.data2, t.format, t.width, t.height,
                                       palettes[shape[5]] if shape[5] else None, t.isColor0Transparent)
        assert len(pixels) == t.width * t.height
        rgba += bytes(c for p in pixels for c in p)
        info += f"{name} {int(t.format)} {t.width} {t.height} {int(t.isColor0Transparent)} {shape[5] or '-'}\n"
    info += "".join(f"palette {name}\n" for name, _ in back.palettes)
    save("textures.rgba", rgba)
    save("textures.info", info.encode())


nsbtx_fixtures()


# --- SARC --------------------------------------------------------------------------------------
# oead (pip install oead==1.3.0, Nintendo's own SARC code) writes the archives and reads them back.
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


# --- 3DS containers: NCCH -------------------------------------------------------------
# pyctr (pip install pyctr==0.7.6) reads each file back and lists what it found, in the
# `*.fields` files: one "name value..." line per item, numbers in decimal. It ignores the media unit
# size in the flags, and the flag that marks compressed code, so the tests do not compare those.
import collections, hashlib, io
from pyctr.type.cci import CCIReader
from pyctr.type.cia import CIAReader, CIASection
from pyctr.crypto.engine import CryptoEngine
from pyctr.type.ncch import NCCHReader, NCCHSection

words32 = lambda *w: pack(f"<{len(w)}I", *w)
pad = lambda data, n: bytes(data) + bytes(-len(data) % n)
PROGRAM = 0x000400000FF3FF00


def fields(name, lines):
    save(name, "".join(" ".join(str(v) for v in line) + "\n" for line in lines).encode())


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

# --- DSP-ADPCM ---------------------------------------------------------------------------------

# Reference decoders: vgmstream r2023 (`vgmstream-cli` on PATH, or named by VGMSTREAM_CLI), and
# ffmpeg 6.1.1. ffmpeg does not round the predicted sample, so it only agrees exactly on
# coefficients that are multiples of 2048.


def dsp_reference(tool, name, data):
    """The 16-bit samples that `tool` decodes from a file called `name`."""
    import array, os, sys, wave

    with tempfile.TemporaryDirectory() as tmp:
        source, target = pathlib.Path(tmp) / name, pathlib.Path(tmp) / "out.wav"
        source.write_bytes(data)
        if tool == "ffmpeg":
            command = ["ffmpeg", "-v", "error", "-i", source, "-c:a", "pcm_s16le", target]
        else:
            command = [os.environ.get("VGMSTREAM_CLI", "vgmstream-cli"), "-i", "-o", target, source]
        subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
        with wave.open(str(target)) as w:
            assert w.getsampwidth() == 2
            samples = array.array("h", w.readframes(w.getnframes()))
    if sys.byteorder == "big":
        samples.byteswap()
    return samples.tobytes()


def dsp_frames(rng, samples):
    """Random frames. Any bytes decode, as long as the pair number is below 8."""
    data = bytearray()
    while len(data) < (samples + 13) // 14 * 8:
        data.append(rng.randrange(8) << 4 | rng.randrange(13))
        data += rng.randbytes(7)
    return bytes(data)


def dsp_file(samples, coefs, history, frames):
    """A mono .dsp file: the header is big-endian."""
    head = pack(">IIIHHIII", samples, samples // 14 * 16 + samples % 14 + 2, 32000, 0, 0, 2, 0, 2)
    head += pack(">16hHHhh", *coefs, 0, frames[0], *history)
    return head.ljust(0x60, b"\0") + frames


def dsp_as_cstm(samples, coefs, history, frames):
    """The same sound as a mono BCSTM of one block, which is what ffmpeg can open."""
    size = samples // 14 * 8 + (samples % 14 and 1 + (samples % 14 + 1) // 2)
    padded = (size + 31) // 32 * 32
    stream = pack("<4B11I", 2, 0, 1, 0, 32000, 0, samples, 1, padded, samples, size, samples, padded, 4, samples)
    stream += pack("<HHI", 0x1F00, 0, 0x18)
    table = pack("<IHHI", 1, 0x4102, 0, 12) + pack("<HHI", 0x300, 0, 8) + pack("<16h14x", *coefs)
    info = pack("<HHI", 0x4100, 0, 24) + bytes(8) + pack("<HHI", 0x101, 0, 24 + len(stream)) + stream + table
    blocks = [(b"INFO", info), (b"SEEK", pack("<2h", *history)), (b"DATA", bytes(0x18) + frames[:size])]
    blocks = [magic + pack("<I", (len(body) + 39) // 32 * 32) + body.ljust((len(body) + 39) // 32 * 32 - 8, b"\0")
              for magic, body in blocks]
    refs, at = b"", 0x40
    for kind, block in enumerate(blocks):
        refs += pack("<HHII", 0x4000 + kind, 0, at, len(block))
        at += len(block)
    head = b"CSTM" + pack("<HHIIHH", 0xFEFF, 0x40, 0x02000000, at, 3, 0) + refs
    return head.ljust(0x40, b"\0") + b"".join(blocks)


def dsp_adpcm_fixtures():
    rng = random.Random(13)
    samples = 14 * 300 + 5
    # Coefficients with fractions, for vgmstream.
    coefs = [c for _ in range(8) for c in (rng.randint(-4096, 4096), rng.randint(-2048, 2048))]
    history = [1234, -567]
    data = save("round.dsp", dsp_file(samples, coefs, history, dsp_frames(rng, samples)))
    save("round.dsp.pcm", dsp_reference("vgmstream", "round.dsp", data))
    # Whole multiples of 2048, on which both decoders must agree.
    coefs = [2048 * c for c in (0, 0, 1, 0, 2, -1, 1, -1, -1, 0, 0, 1, -2, -1, 1, 1)]
    frames = dsp_frames(rng, samples)
    data = save("whole.dsp", dsp_file(samples, coefs, history, frames))
    pcm = save("whole.dsp.pcm", dsp_reference("vgmstream", "whole.dsp", data))
    assert dsp_reference("ffmpeg", "whole.bcstm", dsp_as_cstm(samples, coefs, history, frames)) == pcm


dsp_adpcm_fixtures()

# --- BCSTM -------------------------------------------------------------------------------------

# Every file is decoded by vgmstream r2023. ffmpeg 6.1.1 must give the same samples for the one
# whose coefficients it can decode exactly. Uses dsp_reference and dsp_frames from the DSP-ADPCM section.


def bcstm(encoding, channels, block_len, block_samples, last_len, last_samples, loop=None, coefs=(), history=()):
    """A BCSTM. `channels` holds the bytes of each channel, `history` the SEEK entry of each block."""
    count, blocks = len(channels), (len(channels[0]) - 1) // block_len + 1
    stride = (last_len + 31) // 32 * 32
    samples = (blocks - 1) * block_samples + last_samples
    body = b"".join(c[b * block_len:(b + 1) * block_len] for b in range(blocks - 1) for c in channels)
    body += b"".join(c[(blocks - 1) * block_len:].ljust(stride, b"\0") for c in channels)

    stream = pack("<4B11I", encoding, loop is not None, count, 0, 32000, loop or 0, samples, blocks, block_len,
                  block_samples, last_len, last_samples, stride, 4, block_samples)
    stream += pack("<HHI", 0x1F00, 0, 0x18)
    entries, adpcm = b"", b""
    for i, c in enumerate(coefs):
        # Entry i is at 4 + 8 * count + 8 * i from the table, its data after all the entries.
        start = 4 + 16 * count + 46 * i
        entries += pack("<HHI", 0x300, 0, start - (4 + 8 * count + 8 * i))
        # The starting history is zero, as vgmstream takes it to be. The loop context is made up.
        adpcm += pack("<16hBxhhBxhh2x", *c, channels[i][0], 0, 0, 0x21, 100 + i, -200 - i)
    refs = b"".join(pack("<HHI", 0x4102, 0, 4 + 8 * count + 8 * i) for i in range(count))
    table = pack("<I", count) + refs + entries + adpcm if coefs else bytes(4)
    info = pack("<HHI", 0x4100, 0, 24) + pack("<HHI", 0, 0, 0xFFFFFFFF)
    info += pack("<HHI", 0x101, 0, 24 + len(stream)) + stream + table

    sections = [(0x4000, b"INFO", info)]
    if coefs:
        seek = b"".join(pack("<2h", *h) for block in history for h in block)
        sections.append((0x4001, b"SEEK", seek))
    sections.append((0x4002, b"DATA", bytes(0x18) + body))
    refs, out, at = b"", b"", 0x40
    for kind, magic, content in sections:
        size = (len(content) + 39) // 32 * 32
        refs += pack("<HHII", kind, 0, at, size)
        out += magic + pack("<I", size) + content.ljust(size - 8, b"\0")
        at += size
    head = b"CSTM" + pack("<HHIIHH", 0xFEFF, 0x40, 0x02000000, at, len(sections), 0) + refs
    return head.ljust(0x40, b"\0") + out


def bcstm_save(name, data, ffmpeg=True):
    save(name, data)
    pcm = save(name + ".pcm", dsp_reference("vgmstream", name, data))
    if ffmpeg:
        assert dsp_reference("ffmpeg", name, data) == pcm, name
    return pcm


def bcstm_dsp(rng, name, coefs, ffmpeg):
    """Two channels of 3 blocks of 8 frames, the last one short, looped."""
    samples = 2 * 112 + 61
    size = samples // 14 * 8 + 1 + (samples % 14 + 1) // 2
    frames = [dsp_frames(rng, samples)[:size] for _ in coefs]
    args = (2, frames, 64, 112, size - 128, 61, 30, coefs)
    # vgmstream ignores the SEEK block, so its output gives the history to put there.
    first = dsp_reference("vgmstream", name, bcstm(*args, [[(0, 0)] * 2] * 3))
    at = lambda sample, ch: int.from_bytes(first[(sample * 2 + ch) * 2:][:2], "little", signed=True)
    history = [[(0, 0)] * 2] + [[(at(b * 112 - 1, ch), at(b * 112 - 2, ch)) for ch in (0, 1)] for b in (1, 2)]
    assert bcstm_save(name, bcstm(*args, history), ffmpeg) == first
    save(name + ".seek", "".join(f"{a} {b}\n" for block in history for a, b in block).encode())


def bcstm_fields(names):
    """What vgmstream reads from the headers."""
    import json, os

    lines = []
    for name in names:
        out = subprocess.run([os.environ.get("VGMSTREAM_CLI", "vgmstream-cli"), "-m", "-I", OUT / name],
                             check=True, capture_output=True).stdout
        info = json.loads(out.splitlines()[0])
        loop = info.get("loopingInfo") or {"start": -1}
        lines.append((name, info["sampleRate"], info["channels"], info["numberOfSamples"], loop["start"]))
    save("bcstm.fields", "".join(" ".join(map(str, line)) + "\n" for line in lines).encode())


def bcstm_fixtures():
    rng = random.Random(14)
    coefs = [[c for _ in range(8) for c in (rng.randint(-4096, 4096), rng.randint(-2048, 2048))] for _ in "lr"]
    bcstm_dsp(rng, "round.bcstm", coefs, ffmpeg=False)
    # Pairs that neither die away at once nor run into the limits all the time.
    pairs = [(0, 0), (2048, 0), (0, 0), (0, 2048), (2048, -2048), (0, -2048), (-2048, 0), (0, 0)]
    coefs = [sum(map(list, pairs), []), sum(map(list, reversed(pairs)), [])]
    bcstm_dsp(rng, "whole.bcstm", coefs, ffmpeg=True)
    # PCM: ffmpeg starts these 24 bytes early, at the front of the DATA block, so vgmstream only.
    bcstm_save("pcm8.bcstm", bcstm(0, [rng.randbytes(150), rng.randbytes(150)], 64, 64, 22, 22), ffmpeg=False)
    # PCM16, looped from the first sample, with three channels.
    waves = [rng.randbytes(2 * 85) for _ in range(3)]
    bcstm_save("pcm16.bcstm", bcstm(1, waves, 64, 32, 42, 21, loop=0), ffmpeg=False)
    bcstm_fields(["round.bcstm", "whole.bcstm", "pcm8.bcstm", "pcm16.bcstm"])


bcstm_fixtures()


# --- 3DS RomFS ----------------------------------------------------------------------------------
# Written here, as no installed tool writes RomFS; pyctr 0.7.6 reads it back and lists what it found
# in test.romfs.files and bare.romfs.files: "dir<tab>path" and "file<tab>path<tab>offset<tab>size",
# offsets counting from the start of the file.
def ctr_romfs_fixtures():
    import io
    from struct import pack
    from pyctr.type.romfs import RomFSReader, RomFSDirectoryEntry

    none = 0xFFFFFFFF
    # name: bytes for a file, dict for a directory. The order is the order of the sibling lists.
    tree = {
        "zz.txt": b"last in the alphabet, first in the list\n",
        "empty": b"",
        "sub": {"x": bytes(range(256)) * 3, "deeper": {"z": b"z", "nothing": {}}, "y": b"why"},
        "héllo wörld.bin": b"\1\2\3\4\5",
        "日本 😀": {"a": b"nested under a name outside the basic plane"},
        "a.txt": b"A\n",
    }

    def level3():
        dirs, files, data = bytearray(), bytearray(), bytearray()

        def entry(table, fixed, name):
            at = len(table)
            raw = name.encode("utf-16le")
            table.extend(bytes(fixed - 4) + pack("<I", len(raw)) + raw + bytes(-len(raw) % 4))
            return at

        def patch(table, at, *words):
            table[at : at + 4 * len(words)] = pack(f"<{len(words)}I", *words)

        def fill(at, node):
            subdirs = [(entry(dirs, 0x18, n), c) for n, c in node.items() if isinstance(c, dict)]
            inside = []
            for name, content in node.items():
                if not isinstance(content, dict):
                    inside.append(entry(files, 0x20, name))
                    data.extend(bytes(-len(data) % 16))
                    files[inside[-1] + 8 : inside[-1] + 24] = pack("<QQ", len(data), len(content))
                    data.extend(content)
            patch(dirs, at + 8, subdirs[0][0] if subdirs else none, inside[0] if inside else none)
            for i, f in enumerate(inside):
                patch(files, f, at, inside[i + 1] if i + 1 < len(inside) else none)
                patch(files, f + 24, none)
            for i, (d, content) in enumerate(subdirs):
                patch(dirs, d, at, subdirs[i + 1][0] if i + 1 < len(subdirs) else none)
                patch(dirs, d + 16, none)
                fill(d, content)

        entry(dirs, 0x18, "")
        patch(dirs, 0, 0, none)
        patch(dirs, 16, none)
        fill(0, tree)
        buckets = pack("<3I", none, none, none)  # lookups by hash are used by neither reader
        at, header = 0x28, [0x28]
        for table in (buckets, dirs, buckets, files):
            header += [at, len(table)]
            at += len(table)
        start = (at + 15) // 16 * 16
        body = pack("<10I", *header, start) + buckets + dirs + buckets + files
        return body + bytes(start - at) + data

    def read_back(name, image):
        (OUT / name).write_bytes(image)
        lines = []
        with RomFSReader(io.BytesIO(image)) as r:
            def walk(path, node):
                info = r.get_info_from_path(path)
                if isinstance(info, RomFSDirectoryEntry):
                    assert set(info.contents) == set(node)
                    lines.append(f"dir\t{path}")
                    for child in info.contents:
                        walk(path.rstrip("/") + "/" + child, node[child])
                else:
                    assert r.open(path).read() == node
                    lines.append(f"file\t{path}\t{r.data_offset + info.offset}\t{info.size}")
            walk("/", tree)
        (OUT / (name + ".files")).write_bytes("".join(l + "\n" for l in lines).encode())

    body = level3()
    # 0x20 bytes of master hash put level 3 at 0x1000. The hashes themselves are left as zeros.
    ivfc = b"IVFC" + pack("<II", 0x10000, 0x20) + pack("<QQII", 0, 0x20, 12, 0) * 2
    ivfc += pack("<QQII", 0, len(body), 12, 0) + pack("<II", 0x5C, 0)
    read_back("test.romfs", ivfc.ljust(0x1000, b"\0") + body)
    read_back("bare.romfs", body)


ctr_romfs_fixtures()


# --- 3DS SMDH -----------------------------------------------------------------------------------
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


# --- 3DS ExeFS ----------------------------------------------------------------------------------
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


# --- Several formats at once --------------------------------------------------------------------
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


# --- DS cells: NCER -----------------------------------------------------------------------------
# Our own code writes the files, as ndspy cannot. What the objects and cells mean is read by
# Nds4j 1.0.0 (io.github.turtleisaac:Nds4j, Java), which tools/DumpNcer.java runs on each file to
# write `*.dump`. Needs NDS4J_JAR (the jar from Maven Central) and java/javac on PATH or in
# JAVA_HOME/bin.
def ncer_fixtures():
    import os

    r = random.Random(7)

    def objects(n):
        out = b""
        for _ in range(n):
            affine = r.randrange(3) == 0
            attr0 = r.randrange(256) | affine << 8 | r.randrange(2) << 9 | r.randrange(3) << 10
            attr0 |= r.randrange(2) << 12 | r.randrange(2) << 13 | r.randrange(3) << 14
            attr1 = r.randrange(512) | r.randrange(32) << 9 | r.randrange(4) << 14
            out += pack("<HHH", attr0, attr1, r.randrange(1 << 16))
        return out

    def ncer(bounds, counts, mapping=0, labels=False):
        table, objs = b"", b""
        for n in counts:
            table += pack("<HHI", n, r.randrange(1 << 16) & 0xFF00 | 0, len(objs))
            if bounds:
                table += pack("<4h", *(r.randrange(-200, 200) for _ in range(4)))
            objs += objects(n)
        head = pack("<HHIIIII", len(counts), int(bounds), 0x18, mapping, 0, 0, 0)
        sections = [(b"KBEC", head + table + objs + bytes(-len(objs) % 4))]
        if labels:
            names = b"".join(b"cell%d\0" % i for i in range(len(counts)))
            offsets = pack(f"<{len(counts)}I", *(sum(len(b"cell%d\0" % j) for j in range(i)) for i in range(len(counts))))
            sections += [(b"LBAL", offsets + names + bytes(-len(names) % 4)), (b"TXEU", pack("<I", 0))]
        return nitro(b"RECN", *sections)

    files = {
        "cells.ncer": ncer(True, [3, 0, 1, 8, 2, 5, 1, 1]),
        "cells_small.ncer": ncer(False, [2, 6, 0, 4, 1], mapping=2),
        "cells_named.ncer": ncer(True, [2, 3, 1], mapping=4, labels=True),
        "cells_none.ncer": ncer(False, []),
    }
    for name, data in files.items():
        save(name, data)
    jar = os.environ["NDS4J_JAR"]
    java = pathlib.Path(os.environ.get("JAVA_HOME", "")) / "bin"
    java, javac = (str(java / x) if (java / x).exists() else x for x in ("java", "javac"))
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run([javac, "-cp", jar, "-d", tmp, str(pathlib.Path(__file__).parent / "DumpNcer.java")], check=True)
        dump = subprocess.run([java, "-cp", f"{jar}:{tmp}", "DumpNcer", *(str(OUT / n) for n in files)],
                              check=True, capture_output=True, text=True).stdout
    assert "error" not in dump
    for name in files:
        head = f"file {name}\n"
        body = dump.split(head, 1)[1].split("file ", 1)[0]
        save(name + ".dump", body.encode())


ncer_fixtures()


# --- 3DS archives: GARC -------------------------------------------------------------------------
# Our own code writes most of the archives, as no tool reads or writes them for Python. What they
# mean is read by pk3DS (GPL, C#, commit recorded in the pull request): `Pk3dsRef garc-dump`, built
# from tools/Pk3dsRef and pk3DS's own GARC.cs, writes `*.dump` (offsets, lengths and bytes of each
# file, slot by slot). pk3DS also writes `packed4.garc` and `packed6.garc` from a folder, with its
# own packer. Needs PK3DS_CTR (the folder pk3DS.Core/CTR of a pk3DS checkout) and `dotnet`
# (DOTNET, or on PATH).
def pk3ds_ref(*args):
    import os

    src = pathlib.Path(__file__).parent / "Pk3dsRef"
    dotnet = os.environ.get("DOTNET", "dotnet")
    with tempfile.TemporaryDirectory() as tmp:
        proj = pathlib.Path(tmp) / "proj"
        shutil.copytree(src, proj)
        subprocess.run([dotnet, "build", "-c", "Release", "-o", str(pathlib.Path(tmp) / "bin"), "-v", "q",
                        f"-p:Pk3dsCtr={os.environ['PK3DS_CTR']}", str(proj)], check=True, capture_output=True)
        return subprocess.run([dotnet, str(pathlib.Path(tmp) / "bin" / "Pk3dsRef.dll"), *map(str, args)],
                              check=True, capture_output=True, text=True).stdout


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


# --- 3DS archives: DARC -------------------------------------------------------------------------
# Our own code writes the archives, and the list of paths and files that went into each one
# (`*.files`, as for SARC). What the entries mean is read by pk3DS's own DARC class (see GARC above):
# `Pk3dsRef darc-dump` writes `*.dump`, with each entry's name, directory end or file offset and
# length, and the bytes of each file.
def darc_fixtures():
    r = random.Random(13)
    blob = lambda n: bytes(r.randrange(256) for _ in range(n))

    def darc(tree, align):
        """`tree` maps names to bytes (files) or to dicts (directories)."""
        entries, names = [], [""]  # what is stored: [is_dir, name index, parent/offset, end/size, data]
        entries.append([True, 0, 0, None, b""])
        names.append(".")
        entries.append([True, 1, 0, None, b""])
        listing = []

        def add(tree, parent, prefix):
            for name, node in tree.items():
                names.append(name)
                if isinstance(node, dict):
                    at = len(entries)
                    entries.append([True, len(names) - 1, parent, None, b""])
                    add(node, at, prefix + name + "/")
                    entries[at][3] = len(entries)
                else:
                    entries.append([False, len(names) - 1, 0, len(node), node])
                    listing.append((prefix + name, node))

        add(tree, 1, "./")
        entries[0][3] = entries[1][3] = len(entries)
        offsets, text = [], b""
        for name in names:
            offsets.append(len(text))
            text += (name + "\0").encode("utf-16-le")
        table = len(entries) * 12 + len(text)
        start = 0x1C + table + -(0x1C + table) % align
        data, rows = b"", b""
        for is_dir, name, a, b, content in entries:
            if not is_dir:
                data += bytes(-len(data) % 4)  # every file starts on a word
                a = start + len(data)
                data += content
            rows += pack("<III", offsets[name] | is_dir << 24, a, b)
        head = b"darc" + pack("<HHIIIII", 0xFEFF, 0x1C, 0x01000000, start + len(data), 0x1C, table, start)
        return head + rows + text + bytes(start - 0x1C - table) + data, listing

    sub = {"b.bin": blob(33), "deep": {"c.bin": blob(5), "empty.bin": b""}, "d.bin": blob(64)}
    trees = {
        "tree.darc": ({"a.bin": blob(10), "sub": sub, "e.bin": b"", "\u00fcn\u00ef.bin": blob(7), "last": {"z": blob(3)}}, 4),
        "tree_aligned.darc": ({"a.bin": blob(10), "sub": sub, "\u65e5\u672c": {"k.bin": blob(9)}}, 0x80),
        "flat.darc": ({f"{i}.bin": blob(i * 5) for i in range(6)}, 0x20),
        "empty.darc": ({}, 4),
    }
    files = {}
    for name, (tree, align) in trees.items():
        data, listing = darc(tree, align)
        files[name] = data
        save(name, data)
        save(name + ".files", b"".join(pack("<I", len(p.encode())) + p.encode() + pack("<I", len(c)) + c for p, c in listing))
    dump = pk3ds_ref("darc-dump", *(OUT / n for n in files))
    assert "error" not in dump
    for name in files:
        save(name + ".dump", (dump.split(f"== {name}\n", 1)[1].split("\n== ", 1)[0].rstrip("\n") + "\n").encode())


darc_fixtures()


# --- DS sound: SSEQ -----------------------------------------------------------------------------
def sseq_lines(data, starts=(0,)):
    """One line for every command that ndspy reaches: offset, length and what it is."""
    import ndspy.soundSequence as S

    events, _ = S.readSequenceEvents(data, list(starts))
    offsets, off = {}, 0
    for e in events:
        offsets[id(e)] = off
        off += e.dataLength
    lines = []
    for e in events:
        if isinstance(e, S.RawDataSequenceEvent):
            continue
        at, n = offsets[id(e)], e.dataLength
        if isinstance(e, S.NoteSequenceEvent):
            what = ("note", e.type, e.velocity | (0x80 if e.unknownFlag else 0), e.duration)
        elif isinstance(e, S.RestSequenceEvent):
            what = ("rest", e.duration)
        elif isinstance(e, S.InstrumentSwitchSequenceEvent):
            what = ("program", e.bankID, e.instrumentID)
        elif isinstance(e, S.BeginTrackSequenceEvent):
            what = ("track", e.trackNumber, offsets[id(e.firstEvent)])
        elif isinstance(e, S.JumpSequenceEvent):
            what = ("jump", offsets[id(e.destination)])
        elif isinstance(e, S.CallSequenceEvent):
            what = ("call", offsets[id(e.destination)])
        elif isinstance(e, S.RandomSequenceEvent):
            what = ("prefixed", 0xA0, e.subType)
        elif isinstance(e, S.FromVariableSequenceEvent):
            what = ("prefixed", 0xA1, e.subType)
        elif isinstance(e, S.IfSequenceEvent):
            what = ("if",)
        elif 0xB0 <= e.type <= 0xBD:
            what = ("variable", e.type, e.variableID, e.value)
        elif isinstance(e, S.BeginLoopSequenceEvent):
            what = ("loopstart", e.loopCount)
        elif isinstance(e, S.EndLoopSequenceEvent):
            what = ("loopend",)
        elif isinstance(e, S.ReturnSequenceEvent):
            what = ("return",)
        elif isinstance(e, S.DefineTracksSequenceEvent):
            what = ("alloc", sum(1 << t for t in e.trackNumbers))
        elif isinstance(e, S.EndTrackSequenceEvent):
            what = ("end",)
        else:
            what = ("command", e.type, int(e.value) & 0xFFFF)
        lines.append((at, n) + what)
    return lines


def sseq_places(commands):
    """Where the places in a list of commands are: see sseq_file."""
    places, at = {}, 0
    for c in commands:
        if isinstance(c, str) and c.endswith(":"):
            places[c[:-1]] = at
        else:
            at += 3 if isinstance(c, str) else len(c)
    return places


def sseq_file(commands):
    """An SSEQ around commands, which are bytes or the name of a place to jump to (three bytes).
    A place is a string in the list that ends with ':'."""
    places = sseq_places(commands)
    body = b"".join(
        (places[c].to_bytes(3, "little") if isinstance(c, str) else c)
        for c in commands
        if not (isinstance(c, str) and c.endswith(":"))
    )
    body += bytes(-len(body) % 4)
    size = 0x1C + len(body)
    head = pack("<4sHHIHH", b"SSEQ", 0xFEFF, 0x100, size, 0x10, 1) + pack("<4sII", b"DATA", size - 0x10, 0x1C)
    return head + body


def sseq_fixtures():
    import ndspy.soundSequence as S

    def varlen(n):
        out = [n & 0x7F]
        while n >> 7:
            n >>= 7
            out.append(n & 0x7F | 0x80)
        return bytes(reversed(out))

    def note(pitch, velocity, duration):
        return bytes([pitch, velocity]) + varlen(duration)

    simple = [0xC0, 0xC1, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xCB, 0xCC, 0xCD,
              0xCE, 0xCF, 0xD0, 0xD1, 0xD2, 0xD3, 0xD5, 0xD6]
    body = [
        pack("<BH", 0xFE, 0b11), b"\x93\x01", "one",
        pack("<BH", 0xE1, 120), pack("<BH", 0xE3, 0xFFF0),
        b"\x81" + varlen(1 << 7 | 5), b"\x81" + varlen(0x3FFF),
        note(60, 100, 1), note(0, 0x80 | 127, 300), note(127, 1, 0x1FFFFF), b"\x80" + varlen(0), b"\x80" + varlen(129),
        # Four of them only take a few values, or ndspy refuses them.
        *[bytes([c, 1 if c in (0xC7, 0xC8, 0xCC, 0xCE) else 0x90 + c - 0xC0]) for c in simple],
        b"\xD4\x03", note(64, 90, 24), b"\xFC",
        *[pack("<BBh", op, op - 0xB0, (-1) ** op * (op - 0xAF) * 1000) for op in range(0xB0, 0xBE)],
        b"\xA2", b"\x94", "skip",
        b"\xA0" + note(62, 80, 0)[:2] + pack("<hh", -3, 20),
        b"\xA0\x80" + pack("<hh", 1, 100), b"\xA0\x81" + pack("<hh", 0, 1000), b"\xA0\xC1" + pack("<hh", -5, 5),
        b"\xA1\xB3\x02\x03", b"\xA1\xB0\x00\x01", b"\xA1\x80\x07", b"\xA1\xC1\x04", b"\xA1\x81\x09",
        "skip:", b"\x95", "sub",
        note(67, 60, 12), "again:", b"\x80" + varlen(48), b"\x94", "again",
        "sub:", note(72, 64, 6), b"\xFD",
        "one:", b"\x81\x02", note(55, 70, 96), b"\x80" + varlen(96), b"\xFF",
    ]
    data = save("music.sseq", sseq_file(body))
    start = int.from_bytes(data[0x18:0x1C], "little")
    sseq = ndspy.soundSequence.SSEQ(data)
    # ndspy reads it back as it finds it; the lines are what a command decoder has to agree with.
    fields("music.fields", sseq_lines(data[start:]))
    assert sseq.parsed is False
    assert any(line[2] == "prefixed" for line in sseq_lines(data[start:]))


sseq_fixtures()


# --- DS sound: SBNK -----------------------------------------------------------------------------
def sbnk_lines(data):
    """One line per instrument slot, as ndspy reads the record: what is there and its note definitions."""
    import struct
    import ndspy.soundBank as B

    def note(n):
        return f"{int(n.type)} {n.waveID} {n.waveArchiveIDID} {n.pitch} {n.attack} {n.decay} {n.sustain} {n.release} {n.pan}"

    lines = []
    for i in range(struct.unpack_from("<I", data, 0x38)[0]):
        kind, at = struct.unpack_from("<BHx", data, 0x3C + 4 * i)
        cls = B.instrumentClass(kind)
        if cls is None:
            lines.append(f"{i} empty")
            continue
        inst, _ = cls.fromData(kind, data, at)
        if isinstance(inst, B.SingleNoteInstrument):
            lines.append(f"{i} single {note(inst.noteDefinition)}")
        elif isinstance(inst, B.RangeInstrument):
            last = inst.firstPitch + len(inst.noteDefinitions) - 1
            lines.append(f"{i} range {inst.firstPitch} {last} " + " ".join(note(d) for d in inst.noteDefinitions))
        else:
            lines.append(f"{i} regional " + " ".join(f"{r.lastPitch} {note(r.noteDefinition)}" for r in inst.regions))
    return lines


def sbnk_fixtures():
    import ndspy.soundBank as B

    rng = random.Random(7)

    def note(kind, index=0):
        return B.NoteDefinition(
            waveID_dutyCycle=rng.randrange(0x10000) if kind == 1 else index, waveArchiveIDID=rng.randrange(4),
            pitch=rng.randrange(1, 128), attack=rng.randrange(256), decay=rng.randrange(256),
            sustain=rng.randrange(256), release=rng.randrange(256), pan=rng.randrange(128), type=kind)

    instruments = [
        B.SingleNoteInstrument(note(1)),
        None,
        B.SingleNoteInstrument(note(2, 5)),
        B.SingleNoteInstrument(note(3)),
        B.RangeInstrument(36, [note(1) for _ in range(5)]),
        B.RangeInstrument(60, [note(2, i % 8) for i in range(1)]),
        B.RegionalInstrument([B.RegionalInstrument.Region(e, note(1)) for e in (30, 60, 90, 127)]),
        B.RegionalInstrument([B.RegionalInstrument.Region(e, note(1)) for e in (0, 10, 20, 30, 40, 50, 60, 127)]),
        B.RegionalInstrument([B.RegionalInstrument.Region(127, note(3))]),
        None,
    ]
    data = save("bank.sbnk", B.SBNK.fromInstruments(instruments).save()[0])
    lines = sbnk_lines(data)
    fields("bank.fields", [[line] for line in lines])
    assert [line.split()[1] for line in lines].count("empty") == 2


sbnk_fixtures()


# --- DS sound: SSAR -----------------------------------------------------------------------------
def ssar_fixtures():
    import struct
    import ndspy.soundSequenceArchive as A

    def note(pitch, velocity, duration):
        return bytes([pitch, velocity, duration])

    # The same commands as in a sequence, behind a table: see sseq_file for the places.
    commands = [
        "first:", b"\x81\x03", note(60, 100, 24), b"\x80\x18", note(64, 100, 24), b"\xFF",
        "second:", b"\xFE\x03\x00", b"\x93\x01", "track", b"\xC1\x50", b"\xB0\x01\x05\x00", b"\xA2", b"\x94", "loop",
        "loop:", note(70, 90, 6), b"\x94", "loop", "track:", b"\x95", "sub", b"\xFF", "sub:", b"\xE1\x78\x00", b"\xFD",
        "third:", b"\xA0\x3C\x40" + struct.pack("<hh", -2, 2), b"\xA1\xC0\x04", b"\xFF",
    ]
    offsets = sseq_places(commands)
    body = sseq_file(commands)[0x1C:]
    # (bank, volume, channel pressure, polyphonic pressure, player) for each slot; -1 is no sequence
    table = [
        (offsets["first"], 3, 127, 64, 50, 0),
        (offsets["second"], 513, 100, 1, 2, 3),
        (-1, 0, 0, 0, 0, 0),
        (offsets["third"], 65535, 255, 255, 255, 255),
        (offsets["first"], 1, 2, 3, 4, 5),
    ]
    data_at = 0x20 + 12 * len(table)
    size = data_at + len(body)
    data = pack("<4sHHIHH", b"SSAR", 0xFEFF, 0x100, size, 0x10, 1) + pack("<4sIII", b"DATA", size - 0x10, data_at, len(table))
    data += b"".join(pack("<iH4B2x", *row) for row in table) + body
    data = save("effects.ssar", data)
    ssar = A.SSAR(data)
    rows, starts = [], []
    for i, (_, s) in enumerate(ssar.sequences):
        offset = -1 if s.firstEventOffset is None else s.firstEventOffset
        rows.append(("sequence", i, offset, s.bankID, s.volume, s.channelPressure, s.polyphonicPressure, s.playerID))
        if offset != -1 and offset not in starts:
            starts.append(offset)
    lines = [("event",) + line[:] for line in sseq_lines(data[data_at:size], sorted(starts))]
    fields("effects.fields", rows + lines)


ssar_fixtures()


# --- DS sound: STRM -----------------------------------------------------------------------------
def strm_fixtures():
    from ndspy import WaveType
    import ndspy.soundStream as T

    rng = random.Random(9)

    def adpcm_block(body):
        # The header is the first sample and the step index. Small steps keep the stream from
        # clipping, where vgmstream and the DS may differ.
        head = pack("<hBB", rng.randrange(-3000, 3000), rng.randrange(0, 30), 0)
        return head + bytes(rng.choice([0x00, 0x11, 0x22, 0x33, 0x88, 0x99, 0xAA, 0xBB, 0x45, 0xC5]) for _ in range(body))

    def blocks(make, sizes):
        return [make(n) for n in sizes]

    raw = lambda n: rng.randbytes(n)
    streams = {
        # name: (type, looped, loop offset, rate, samples per block, samples in the last block, channels)
        "pcm8": (WaveType.PCM8, True, 10, 8000, 64, 20, [blocks(raw, [64, 64, 20])]),
        "pcm16": (WaveType.PCM16, False, 0, 22050, 32, 12, [blocks(raw, [64, 64, 24]) for _ in range(2)]),
        # An ADPCM block has four bytes of header and two samples in each byte after.
        "adpcm": (WaveType.ADPCM, True, 64, 32768, 64, 32, [blocks(adpcm_block, [32, 32, 16]) for _ in range(2)]),
        "adpcm1": (WaveType.ADPCM, False, 0, 16000, 400, 400, [blocks(adpcm_block, [200])]),
    }
    lines = []
    for name, (wave, looped, loop, rate, per_block, in_last, channels) in streams.items():
        strm = T.STRM.fromChannels(channels)
        strm.waveType, strm.isLooped, strm.loopOffset, strm.sampleRate = wave, looped, loop, rate
        strm.samplesPerBlock, strm.samplesInLastBlock = per_block, in_last
        data = strm.save()[0]
        back = T.STRM(data)
        if name == "adpcm1":
            # ndspy leaves the four bytes of header out of the sizes of a stream of one block, and
            # reads them back in. vgmstream counts them, as the other streams do, so does this.
            data = bytearray(data)
            for at in (0x30, 0x38):
                data[at:at + 4] = pack("<I", int.from_bytes(data[at:at + 4], "little") + 4)
            data = bytes(data)
        save(name + ".strm", data)
        save(name + ".strm.pcm", dsp_reference("vgmstream", name + ".strm", data))
        lines.append((name, int(back.waveType), int(back.isLooped), len(back.channels), back.sampleRate, back.loopOffset,
                      (len(back.channels[0]) - 1) * back.samplesPerBlock + back.samplesInLastBlock, len(back.channels[0])))
    fields("strm.fields", lines)


strm_fixtures()


# --- 3DS textures: PICA200 ----------------------------------------------------------------------
# The texture formats of the 3DS GPU, 16x32 pixels of random bytes each (random bytes are valid for
# every format but ETC1, see below). Two independent implementations read them:
# - 3DSkit (Tyulis/3DSkit, GPLv3, Python): `py3DSkit/graphx.py` is loaded from a checkout
#   (DSKIT_DIR, never committed) and writes `pica200_<format>.3dskit`, RGBA bytes. It is wrong for
#   RGBA8 (it reads the bytes as R, G, B, A, the 3DS stores A, B, G, R) and for A4 (it has the
#   same number as L4), so those two are not written.
# - pk3DS's BCLIM code (see GARC below), through `Pk3dsRef bclim-dump` on the same bytes in a BCLIM
#   wrapper: `pica200_<format>.pk3ds`, rows of RGBA in hex. It has no ETC1. It keeps 4-bit
#   channels as they are (0 to 15), gives HILO8 a blue of 255, and turns 6-bit green into 0 to 252.
# Needs DSKIT_DIR and PK3DS_CTR.
PICA_FORMATS = [  # GPU number, name, 3DSkit name, BCLIM number, bits per pixel
    (0, "rgba8", None, 9, 32), (1, "rgb8", "RGB8", 6, 24), (2, "rgba5551", "RGBA5551", 7, 16),
    (3, "rgb565", "RGB565", 5, 16), (4, "rgba4", "RGBA4", 8, 16), (5, "la8", "LA8", 3, 16),
    (6, "hilo8", "RG8", 4, 16), (7, "l8", "L8", 0, 8), (8, "a8", "A8", 1, 8), (9, "la4", "LA4", 2, 8),
    (10, "l4", "L4", 12, 4), (11, "a4", None, 13, 4), (12, "etc1", "ETC1", 10, 4), (13, "etc1a4", "ETC1A4", 11, 8),
]


def etc1_blocks_3ds(r, count):
    """Random ETC1 blocks in 3DS byte order. Differential blocks whose second colour would leave the
    5-bit range are changed (that is undefined, and the implementations disagree about it)."""
    out = b""
    for _ in range(count):
        bits = r.getrandbits(64)
        if bits >> 33 & 1:
            for top in (60, 52, 44):
                first = bits >> (top - 1) & 31
                delta = (bits >> (top - 4) & 7 ^ 4) - 4
                if not 0 <= first + delta <= 31:
                    bits &= ~(7 << (top - 4))
        out += bits.to_bytes(8, "little")
    return out


def load_graphx():
    """3DSkit's graphx.py, from DSKIT_DIR."""
    import os, sys

    # NumPy 2 refuses `uint8 + negative number`, which its ETC1 code does: the two colour arrays
    # are made wider, and nothing else is changed.
    code = (pathlib.Path(os.environ["DSKIT_DIR"]) / "py3DSkit" / "graphx.py").read_text()
    for name in ("color1", "color2"):
        assert f"{name} = np.zeros(3, dtype=np.uint8)" in code
        code = code.replace(f"{name} = np.zeros(3, dtype=np.uint8)", f"{name} = np.zeros(3, dtype=np.int32)")
    graphx = type(sys)("graphx")
    exec(compile(code, "graphx.py", "exec"), graphx.__dict__)
    return graphx


def pica200_fixtures():
    import numpy as np

    graphx = load_graphx()
    r = random.Random(21)
    w, h = 16, 32
    pk3ds_in = {}
    with tempfile.TemporaryDirectory() as tmp:
        for gpu, name, dskit, bclim, bits in PICA_FORMATS:
            size = w * h * bits // 8
            if name == "etc1":
                data = etc1_blocks_3ds(r, size // 8)
            elif name == "etc1a4":
                data = b"".join(bytes(r.randrange(256) for _ in range(8)) + etc1_blocks_3ds(r, 1) for _ in range(size // 16))
            else:
                data = bytes(r.randrange(256) for _ in range(size))
            assert len(data) == size
            save(f"pica200_{name}.bin", data)
            if dskit:
                out = np.zeros(w * h * 4, dtype=np.uint8)
                graphx.extractTiledTexture(np.frombuffer(data, dtype=np.uint8), out, w, h, getattr(graphx, dskit), -1, True)
                save(f"pica200_{name}.3dskit", out.tobytes())
            # pk3DS reads a 4-byte word for each 3-byte RGB8 pixel, so it always fails on the last one.
            if name not in ("etc1", "etc1a4", "rgb8"):
                footer = b"CLIM" + pack("<HHIIHH", 0xFEFF, 0x14, 0x02020000, len(data) + 0x28, 1, 0)
                footer += pack("<4sIHHBBHI", b"imag", 0x10, w, h, bclim, 0, 0, len(data))
                (pathlib.Path(tmp) / f"{name}.bclim").write_bytes(data + footer)
                pk3ds_in[name] = pathlib.Path(tmp) / f"{name}.bclim"
        dump = pk3ds_ref("bclim-dump", *pk3ds_in.values())
        assert "error" not in dump, [l for l in dump.split("\n") if l.startswith("==") or l == "error"]
        for name in pk3ds_in:
            part = dump.split(f"== {name}.bclim\n", 1)[1].split("\n== ", 1)[0].rstrip("\n")
            header, rows = part.split("\n", 1)
            assert header.startswith(f"bclim valid 1 width {w} height {h} format "), header
            save(f"pica200_{name}.pk3ds", (rows + "\n").encode())


pica200_fixtures()


# --- 3DS images: BCLIM --------------------------------------------------------------------------
# BCLIM files written by our own code (no tool writes them on Linux), one of each format at two
# sizes that are not powers of two, with random pixels. What they mean is read by the same two
# implementations as for PICA200 above: pk3DS's BCLIM class (`*.pk3ds`, rows of RGBA in hex, cropped
# to the image size; not for ETC1 and RGB8) and 3DSkit (`*.3dskit`, RGBA bytes, cropped; not for
# RGBA8 and A4). The palette variant of Pokemon X and Y is written too, and read by pk3DS, which
# decodes its colours as RGB565 (ours are RGBA5551, as in the real files), so the test compares the
# two through the palette; pk3DS cannot read a palette of exactly 16 colours, so there is none.
# Needs DSKIT_DIR and PK3DS_CTR.
def clim(data, width, height, fmt, orientation=0, prefix=b""):
    foot = b"CLIM" + pack("<HHIIHH", 0xFEFF, 0x14, 0x02020000, len(prefix) + len(data) + 0x28, 1, 0)
    foot += pack("<4sIHHBBHI", b"imag", 0x10, width, height, fmt, orientation, 0, len(data))
    return prefix + data + foot


def bclim_fixtures():
    import numpy as np

    graphx = load_graphx()
    r = random.Random(23)
    pad = lambda n: max(8, 1 << (n - 1).bit_length())
    files = {}
    for w, h in [(20, 12), (12, 20)]:
        for gpu, name, dskit, bclim, bits in PICA_FORMATS:
            size = pad(w) * pad(h) * bits // 8
            if name == "etc1":
                data = etc1_blocks_3ds(r, size // 8)
            elif name == "etc1a4":
                data = b"".join(bytes(r.randrange(256) for _ in range(8)) + etc1_blocks_3ds(r, 1) for _ in range(size // 16))
            else:
                data = bytes(r.randrange(256) for _ in range(size))
            key = f"bclim_{name}_{w}x{h}"
            files[key] = clim(data, w, h, bclim)
            if dskit:
                out = np.zeros(pad(w) * pad(h) * 4, dtype=np.uint8)
                graphx.extractTiledTexture(np.frombuffer(data, dtype=np.uint8), out, pad(w), pad(h), getattr(graphx, dskit), -1, True)
                save(key + ".3dskit", out.reshape(pad(h), pad(w), 4)[:h, :w].tobytes())

    def palette(count, w, h):
        """What Pokemon X and Y store: 2, the count, the colours, then square tiles of indices."""
        base = max(pad(w), pad(h))
        colors = [r.randrange(1 << 16) | 1 for _ in range(count)]
        colors[0] = 0xFFFE
        indices = [r.randrange(count) for _ in range(base * base)]
        half = count <= 16
        stream = bytearray()
        for tile in range(base * base // 64):
            tx, ty = tile % (base // 8), tile // (base // 8)
            for i in range(64):
                x = (i & 1) | (i >> 1 & 2) | (i >> 2 & 4)
                y = (i >> 1 & 1) | (i >> 2 & 2) | (i >> 3 & 4)
                stream.append(indices[(ty * 8 + y) * base + tx * 8 + x])
        if half:
            stream = bytearray(a | b << 4 for a, b in zip(stream[::2], stream[1::2]))
        data = pack("<HH", 2, count) + b"".join(pack("<H", c) for c in colors) + bytes(stream)
        return data + bytes(-len(data) % 16)

    for count in (3, 15, 16, 17, 40):
        files[f"bclim_palette{count}"] = clim(palette(count, 40, 30), 40, 30, 7)
    for key, data in files.items():
        save(key + ".bclim", data)
    reads = {k: pathlib.Path(OUT / (k + ".bclim")) for k in files if not any(t in k for t in ("_etc1", "_rgb8_", "palette16"))}
    dump = pk3ds_ref("bclim-dump", *reads.values())
    assert "error" not in dump, [l for l in dump.split("\n") if l.startswith("==") or l == "error"]
    for key in reads:
        part = dump.split(f"== {key}.bclim\n", 1)[1].split("\n== ", 1)[0].rstrip("\n")
        header, rows = part.split("\n", 1)
        assert header.startswith("bclim valid 1 "), header
        save(key + ".pk3ds", (rows + "\n").encode())


bclim_fixtures()


# --- Game Boy: header and checksums -------------------------------------------------------------
# RGBDS 1.0.5 `rgbfix` (MIT, https://github.com/gbdev/rgbds, prebuilt release binary; RGBFIX names
# the program) writes the logo, the header fields and both checksums of synthetic ROMs: what it was
# told is recorded in gb.fields. For the headers of ROMs too big to keep (every size code) and of
# every cartridge type `rgbfix -m list` knows, only the 0x150 bytes of the header are kept.
def gb_fixtures():
    import os

    rgbfix = os.environ.get("RGBFIX", "rgbfix")
    r = random.Random(21)

    def fix(data, *args):
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "rom.gb"
            path.write_bytes(data)
            subprocess.run([rgbfix, "-v", "-p", "0xFF", *args, str(path)], check=True, capture_output=True)
            return path.read_bytes()

    def rom(size):
        # Mostly zeros so that it stays small, with an entry point and some random bytes.
        data = bytearray(size)
        data[0x100:0x104] = bytes([0, 0xC3, 0x50, 0x01])
        for _ in range(64):
            data[r.randrange(0x150, size)] = r.randrange(256)
        return data

    # name, size, rgbfix arguments, title, fields: cgb flag (the last letter of a 16-letter title), sgb flag, type, ram code, destination,
    # old licensee, new licensee, version
    cases = [
        ("plain", 0x8000, ["-t", "PLAIN"], "PLAIN", (0, 0, 0x00, 0, 0, 0, "-", 0)),
        ("color", 0x8000, ["-C", "-t", "COLORONLY", "-m", "MBC5+RAM+BATTERY", "-r", "3", "-n", "2", "-j",
                           "-k", "01", "-l", "0x33", "-s"], "COLORONLY", (0xC0, 3, 0x1B, 3, 1, 0x33, "01", 2)),
        ("both", 0x8000, ["-c", "-t", "FIFTEENCHARSTIT", "-m", "MBC3+TIMER+RAM+BATTERY", "-r", "2"],
         "FIFTEENCHARSTIT", (0x80, 0, 0x10, 2, 0, 0, "-", 0)),
        ("id", 0x8000, ["-c", "-i", "ABCD", "-t", "ELEVENCHARS", "-k", "ZZ", "-l", "0x33"],
         "ELEVENCHARS", (0x80, 0, 0x00, 0, 0, 0x33, "ZZ", 0)),
        ("old", 0x8000, ["-t", "SIXTEENCHARSTITL", "-m", "MBC1+RAM+BATTERY", "-r", "5", "-l", "0x01", "-n", "255"],
         "SIXTEENCHARSTITL", (ord("L"), 0, 0x03, 5, 0, 1, "-", 255)),
        # Padded to the next size by rgbfix, which writes the size code for it.
        ("padded", 0x9000, ["-t", "PADDED", "-m", "MBC2+BATTERY"], "PADDED", (0, 0, 0x06, 0, 0, 0, "-", 0)),
        ("bank4", 0x20000, ["-t", "BANK4", "-m", "MBC1"], "BANK4", (0, 0, 0x01, 0, 0, 0, "-", 0)),
    ]
    lines = []
    for name, size, args, title, (cgb, sgb, kind, ram, dest, old, new, version) in cases:
        data = rom(size)
        # Nothing in the rest of the header is left to chance.
        data[0x104:0x150] = bytes(0x4C)
        out = fix(bytes(data), *args)
        assert out[0x134:0x134 + len(title)] == title.encode()
        save("gb_" + name + ".gb", out)
        lines.append(("gb_" + name + ".gb", len(out), title, cgb, sgb, kind, ram, dest, old, new, version))
    fields("gb.fields", lines)

    # One header per size code, from a ROM of that size.
    sizes = b""
    for code in range(9):
        data = bytearray(0x8000 << code)
        out = fix(bytes(data), "-t", "SIZE")
        assert out[0x148] == code, (code, out[0x148])
        sizes += out[:0x150]
    save("gb_sizes.bin", sizes)

    # One header per cartridge type and RAM size, with the name rgbfix was given.
    listing = subprocess.run([rgbfix, "-m", "list"], check=True, capture_output=True, text=True).stdout
    names = []
    for line in listing.split("Accepted MBC names:")[1].split("TPP1")[0].splitlines():
        for item in line.split(","):
            item = item.strip()
            if "($" in item:
                names.append((item.split(" ")[0], int(item.split("($")[1][:2], 16)))
    types, rows = b"", []
    for i, (kind, code) in enumerate(names):
        out = fix(bytes(0x8000), "-m", kind, "-r", str(i % 6))
        assert out[0x147] == code
        types += out[:0x150]
        rows.append((kind, code, i % 6))
    save("gb_types.bin", types)
    fields("gb_types.fields", rows)


gb_fixtures()


# --- Bitplane tiles (Game Boy, NES, SNES, ...) --------------------------------------------------
# One random indexed picture per depth, written as tile data by other programs, and their bytes
# kept once if they agree: RGBDS 1.0.5 `rgbgfx` (MIT, prebuilt release binary; RGBGFX names it),
# SuperFamiconv 0.12.0-beta4 (MIT, built with cargo from its tag; SUPERFAMICONV names it) and
# `pilbmp2nes.py` from github.com/pinobatch/nrom-template (tools/pilbmp2nes.py, last changed in
# commit 63fa9bc; PILBMP2NES names it, and it needs Pillow 13.0.0). planar.fields says which
# program wrote which: depth, layout, file, programs. Needs `pip install pillow==13.0.0`.
def planar_fixtures():
    import os, sys
    from PIL import Image

    rgbgfx = os.environ.get("RGBGFX", "rgbgfx")
    sfc = os.environ.get("SUPERFAMICONV", "superfamiconv")
    pil = os.environ["PILBMP2NES"]
    r = random.Random(31)
    lines = []
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)

        def run(*args):
            subprocess.run([str(a) for a in args], check=True, capture_output=True)

        for bpp in (1, 2, 4, 8):
            # 8 by 4 tiles, and every colour number is there.
            size = 64 * 32
            indices = bytes(r.randrange(1 << bpp) for _ in range(size))
            assert set(indices) == set(range(1 << bpp))
            save(f"planar{bpp}.idx", indices)
            indexed = Image.new("P", (64, 32))
            indexed.putdata(indices)
            indexed.putpalette([v for i in range(256) for v in (i, i, i)])
            indexed.save(tmp / "indexed.png")
            rgb = Image.new("RGB", (64, 32))
            rgb.putdata([(255 - 255 * i // ((1 << bpp) - 1),) * 3 for i in indices])
            rgb.save(tmp / "rgb.png")

            def pilmap(planes):
                run(sys.executable, "-I", pil, "-p", planes, tmp / "indexed.png", tmp / "pil.bin")
                return (tmp / "pil.bin").read_bytes()

            def sfcmode(mode, *extra):
                run(sfc, "tiles", "-i", tmp / "indexed.png", "-d", tmp / "sfc.bin", "-M", mode, "-R", "-D", "-F", *extra)
                return (tmp / "sfc.bin").read_bytes()

            def rgbgfxdepth(depth):
                colors = ",".join("#%02x%02x%02x" % ((255 - 255 * i // (2 ** depth - 1),) * 3) for i in range(2 ** depth))
                run(rgbgfx, "-d", depth, "-c", colors, "-o", tmp / "gfx.bin", tmp / "rgb.png")
                return (tmp / "gfx.bin").read_bytes()

            pairs = ";".join(",".join(str(p) for p in range(i, i + 2)) for i in range(0, bpp, 2)) if bpp > 1 else "0"
            written = {  # layout: [(program, bytes)]
                "Planes": [("pilbmp2nes", pilmap(";".join(str(p) for p in range(bpp))))],
                "Rows": [("pilbmp2nes", pilmap(",".join(str(p) for p in range(bpp))))],
                "Pairs": [("pilbmp2nes", pilmap(pairs))],
            }
            if bpp == 1:
                written["Rows"].append(("rgbgfx", rgbgfxdepth(1)))
            if bpp == 2:
                written["Rows"] += [("rgbgfx", rgbgfxdepth(2)), ("superfamiconv-gb", sfcmode("gb")),
                                    ("superfamiconv-snes", sfcmode("snes", "-B", "2"))]
                written["Pairs"].append(("superfamiconv-snes", sfcmode("snes", "-B", "2")))
            if bpp == 4:
                written["Pairs"].append(("superfamiconv-snes", sfcmode("snes", "-B", "4")))
                written["Rows"].append(("superfamiconv-sms", sfcmode("sms")))
            if bpp == 8:
                written["Pairs"].append(("superfamiconv-snes", sfcmode("snes", "-B", "8")))
            for layout, outputs in written.items():
                data = outputs[0][1]
                assert len(data) == bpp * 8 * 32
                assert all(o == data for _, o in outputs), (bpp, layout, [n for n, o in outputs if o != data])
                # Where two layouts coincide, the file is the same: keep both names.
                save(f"planar{bpp}.{layout.lower()}", data)
                lines.append((bpp, layout, f"planar{bpp}.{layout.lower()}", "+".join(n for n, _ in outputs)))
    fields("planar.fields", lines)


planar_fixtures()


# --- Reference encoders of Yaz0 and Yay0 --------------------------------------------------------
# A small program built with cargo from the crates szs 0.3.7 (MIT, riidefi's RiiStudio, crates.io
# checksum in the pull request) and yaz0 0.3.0 (MIT). SZS_REF names a build of it, otherwise it is
# built here, which needs a C++ compiler. `szs_ref(command, input, *args)` gives its standard output.
SZS_REF_SOURCE = r'''
use std::io::Write;
fn algo(n: &str) -> szs::EncodeAlgo {
    match n {
        "worst" => szs::EncodeAlgo::WorstCaseEncoding_Rust,
        "mkw" => szs::EncodeAlgo::MKW_Rust,
        "mk8" => szs::EncodeAlgo::MK8,
        "libyaz0" => szs::EncodeAlgo::LibYaz0_ReferenceCVersion,
        "ctlib" => szs::EncodeAlgo::CTLib_ReferenceCVersion,
        "haroohie" => szs::EncodeAlgo::Haroohie_ReferenceCVersion,
        _ => panic!("unknown algorithm"),
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[2]).unwrap();
    let out: Vec<u8> = match a[1].as_str() {
        "szs-yaz0-enc" => szs::encode(&data, algo(&a[3])).unwrap(),
        "szs-yay0-enc" => szs::encode_yay0(&data, algo(&a[3])).unwrap(),
        "szs-yaz0-dec" => szs::decode(&data).unwrap(),
        "szs-yay0-dec" => szs::decode_yay0(&data).unwrap(),
        "crate-yaz0-enc" => {
            let level = match a[3].as_str() {
                "naive" => yaz0::deflate::CompressionLevel::Naive { quality: 10 },
                _ => yaz0::deflate::CompressionLevel::Lookahead { quality: 10 },
            };
            let mut out = Vec::new();
            yaz0::deflate::Yaz0Writer::new(&mut out).compress_and_write(&data, level).unwrap();
            out
        }
        "crate-yaz0-dec" => yaz0::Yaz0Archive::new(std::io::Cursor::new(data)).unwrap().decompress().unwrap(),
        _ => panic!("unknown command"),
    };
    std::io::stdout().write_all(&out).unwrap();
}
'''
SZS_REF_CARGO = '[package]\nname = "szsref"\nversion = "0.0.0"\nedition = "2021"\n[dependencies]\nszs = "=0.3.7"\nyaz0 = "=0.3.0"\n[workspace]\n'
_szs_ref_binary = []


def szs_ref(command, data, *args):
    import os

    if not _szs_ref_binary:
        if os.environ.get("SZS_REF"):
            _szs_ref_binary.append(os.environ["SZS_REF"])
        else:
            build = tempfile.mkdtemp()
            (pathlib.Path(build) / "src").mkdir()
            (pathlib.Path(build) / "Cargo.toml").write_text(SZS_REF_CARGO)
            (pathlib.Path(build) / "src" / "main.rs").write_text(SZS_REF_SOURCE)
            subprocess.run(["cargo", "build", "--release", "-q", "--manifest-path", str(pathlib.Path(build) / "Cargo.toml")],
                           check=True, capture_output=True)
            _szs_ref_binary.append(str(pathlib.Path(build) / "target" / "release" / "szsref"))
    with tempfile.TemporaryDirectory() as tmp:
        path = pathlib.Path(tmp) / "input"
        path.write_bytes(data)
        return subprocess.run([_szs_ref_binary[0], command, str(path), *args], check=True, capture_output=True).stdout


# --- Yaz0 ---------------------------------------------------------------------------------------
# Files written by the encoders of szs, the yaz0 crate, oead 1.3.0 (`oead.yaz0.compress`) and gclib
# (`Yaz0.compress`, MIT, github.com/LagoLunatic/gclib, gclib/yaz0_yay0.py and gclib/fs_helpers.py at
# commit dff7278; GCLIB names the checkout folder), all of which must read each one back to its input.
# yaz0.pack holds the inputs, then the blocks; yaz0.fields lists them: `plain name offset length`,
# `block name encoder offset length`.
def yaz0_fixtures():
    import os, sys

    sys.path.insert(0, os.environ["GCLIB"])
    from io import BytesIO
    from gclib.yaz0_yay0 import Yaz0
    import oead

    r = random.Random(41)
    words = [bytes(r.randrange(256) for _ in range(r.randrange(1, 9))) for _ in range(40)]
    far = bytes(r.randrange(256) for _ in range(4096))
    inputs = {
        "words": b"".join(r.choice(words) for _ in range(1200)) + b"end",
        # Runs of 273 or more need the three-byte match, and 2 to 17 the two-byte one.
        "runs": b"\7" * 5000 + b"ab" * 300 + b"\0" * 20 + b"xyz" * 5,
        "far": far + far + b"x",
        "noise": bytes(r.randrange(256) for _ in range(300)),
        "one": b"x",
        "empty": b"",
    }
    everything = ["szs-worst", "szs-mkw", "szs-mk8", "szs-libyaz0", "szs-ctlib", "szs-haroohie",
                  "crate-naive", "crate-lookahead", "oead-0", "oead-7", "oead-9", "gclib"]
    few = ["szs-mkw", "crate-lookahead", "oead-7", "gclib"]
    use = {"far": few, "noise": few}

    def encode(encoder, data):
        if encoder == "gclib":
            return Yaz0.compress(BytesIO(data)).getvalue()
        kind, arg = encoder.split("-")
        if kind == "szs":
            return szs_ref("szs-yaz0-enc", data, arg)
        if kind == "crate":
            return szs_ref("crate-yaz0-enc", data, arg)
        return bytes(oead.yaz0.compress(data, 0, int(arg)))

    pack, lines = bytearray(), []
    for name, data in inputs.items():
        lines.append(("plain", name, len(pack), len(data)))
        pack += data
    for name, data in inputs.items():
        for encoder in use.get(name, everything):
            block = encode(encoder, data)
            assert block[:4] == b"Yaz0" and int.from_bytes(block[4:8], "big") == len(data)
            # Every reader reads it back. The crate's own reader fails on some empty blocks.
            assert szs_ref("szs-yaz0-dec", block) == data, (name, encoder)
            assert bytes(oead.yaz0.decompress(block)) == data, (name, encoder)
            assert Yaz0.decompress(BytesIO(block)).getvalue() == data, (name, encoder)
            if data:
                assert szs_ref("crate-yaz0-dec", block) == data, (name, encoder)
            lines.append(("block", name, encoder, len(pack), len(block)))
            pack += block
    # The alignment oead puts in the header (bytes 8 to 11) is not read.
    aligned = bytes(oead.yaz0.compress(inputs["words"], 128, 7))
    assert aligned[8:12] == (128).to_bytes(4, "big") and szs_ref("szs-yaz0-dec", aligned) == inputs["words"]
    lines.append(("block", "words", "oead-7-aligned-128", len(pack), len(aligned)))
    pack += aligned
    save("yaz0.pack", bytes(pack))
    fields("yaz0.fields", lines)


yaz0_fixtures()


# --- Yay0 ---------------------------------------------------------------------------------------
# Files written by the six Yay0 encoders of szs (which convert their Yaz0 output) and by gclib's
# `Yay0.compress` (MIT, github.com/LagoLunatic/gclib, gclib/yaz0_yay0.py and gclib/fs_helpers.py at
# commit dff7278; GCLIB names the checkout folder), which both szs and gclib must read back to the
# input. yay0.pack and yay0.fields are laid out as yaz0.pack and yaz0.fields are.
def yay0_fixtures():
    import os, sys

    sys.path.insert(0, os.environ["GCLIB"])
    from io import BytesIO
    from gclib.yaz0_yay0 import Yay0

    r = random.Random(43)
    words = [bytes(r.randrange(256) for _ in range(r.randrange(1, 9))) for _ in range(40)]
    far = bytes(r.randrange(256) for _ in range(4096))
    inputs = {
        "words": b"".join(r.choice(words) for _ in range(1200)) + b"end",
        "runs": b"\7" * 5000 + b"ab" * 300 + b"\0" * 20 + b"xyz" * 5,
        "far": far + far + b"x",
        "noise": bytes(r.randrange(256) for _ in range(300)),
        "one": b"x",
        "empty": b"",
    }
    szs = ["worst", "mkw", "mk8", "libyaz0", "ctlib", "haroohie"]
    pack, lines = bytearray(), []
    for name, data in inputs.items():
        lines.append(("plain", name, len(pack), len(data)))
        pack += data
    for name, data in inputs.items():
        blocks = {f"szs-{a}": szs_ref("szs-yay0-enc", data, a) for a in szs if name not in ("far", "noise") or a == "mkw"}
        blocks["gclib"] = Yay0.compress(BytesIO(data)).getvalue()
        for encoder, block in blocks.items():
            assert block[:4] == b"Yay0" and int.from_bytes(block[4:8], "big") == len(data)
            assert szs_ref("szs-yay0-dec", block) == data, (name, encoder)
            assert Yay0.decompress(BytesIO(block)).getvalue() == data, (name, encoder)
            lines.append(("block", name, encoder, len(pack), len(block)))
            pack += block
    save("yay0.pack", bytes(pack))
    fields("yay0.fields", lines)


yay0_fixtures()

# --- 3DS models: CGFX and BCH ------------------------------------------------------------------
# SPICA (gdkchan, Unlicense, C#; the commit is recorded in the pull request) writes the files with
# its own writers and reads them back: `SpicaRef make` writes one texture of each format at two sizes
# (random pixels) as CGFX and as BCH, and `SpicaRef dump` prints what SPICA reads from a file
# (dictionaries with names, textures with size, format, mip levels and a hash of the pixels). The
# `.spica` file beside each fixture is that dump. Needs SPICA_DIR (a SPICA checkout) and `dotnet`
# (DOTNET, or on PATH).
def spica_ref(*args, build=[]):
    import os

    src = pathlib.Path(__file__).parent / "SpicaRef"
    dotnet = os.environ.get("DOTNET", "dotnet")
    if not build:
        out = pathlib.Path(tempfile.mkdtemp())
        proj = out / "proj"
        shutil.copytree(src, proj)
        subprocess.run([dotnet, "build", "-c", "Release", "-o", str(out / "bin"), "-v", "q",
                        f"-p:SpicaDir={os.environ['SPICA_DIR']}", str(proj)], check=True, capture_output=True)
        build.append(out / "bin" / "SpicaRef.dll")
    return subprocess.run([dotnet, str(build[0]), *map(str, args)], check=True, capture_output=True, text=True).stdout


def spica_fixtures(extension, pick):
    """Copies the files of `SpicaRef make` with the given extension whose name `pick` accepts, with
    their dumps."""
    with tempfile.TemporaryDirectory() as tmp:
        spica_ref("make", tmp)
        for path in sorted(pathlib.Path(tmp).glob("*." + extension)):
            if pick(path.stem):
                save(f"{extension}_{path.name}", path.read_bytes())
                dump = spica_ref("dump", path)
                assert "\nerror\n" not in dump, path
                save(f"{extension}_{path.stem}.spica", dump.split("\n", 1)[1].encode())


def cgfx_fixtures():
    big = ("rgba8_32x24", "etc1_32x24", "la4_32x24")
    spica_fixtures("cgfx", lambda name: name.endswith("16x8") or name in big + ("many", "mips", "empty"))


cgfx_fixtures()


def bch_fixtures():
    big = ("rgba8_32x24", "etc1_32x24", "la4_32x24")
    older = ("many_v7", "many_v8", "many_v20")
    spica_fixtures("bch", lambda name: name.endswith("16x8") or name in big + older + ("many", "mips", "empty"))


bch_fixtures()



# --- BCWAV --------------------------------------------------------------------------------------
# Every file is decoded by vgmstream r2168 (bcwav, in meta/bfwav.c), which also gives the fields.
# Uses dsp_reference and dsp_frames from the DSP-ADPCM section.
def bcwav(encoding, channels, samples, loop=None, coefs=(), rate=32728):
    """A BCWAV. `channels` holds the stored bytes of each channel, `coefs` the 16 coefficients of each."""
    count = len(channels)
    # The table, the entries of the channels, then their ADPCM information.
    entry = lambda i: 4 + 8 * count + 0x14 * i
    adpcm = lambda i: entry(count) + 0x2E * i
    table = pack("<I", count) + b"".join(pack("<HHI", 0x7100, 0, entry(i)) for i in range(count))
    at = 0x18
    for i, c in enumerate(channels):
        kind = 0x300 if coefs else 0
        table += pack("<HHIHHII", 0x1F00, 0, at, kind, 0, adpcm(i) - entry(i) if coefs else 0xFFFFFFFF, 0)
        at += (len(c) + 31) // 32 * 32
    for i, c in enumerate(coefs):
        # The starting history is zero, as vgmstream takes it to be. The loop context is made up.
        table += pack("<16hBxhhBxhh2x", *c, channels[i][0], 0, 0, 0x21, 100 + i, -200 - i)
    body = pack("<BBHIIII", encoding, loop is not None, 0, rate, loop or 0, samples, 0) + table
    sections = [(0x7000, b"INFO", body), (0x7001, b"DATA", bytes(0x18) + b"".join(c.ljust((len(c) + 31) // 32 * 32, b"\0") for c in channels))]
    refs, out, start = b"", b"", 0x40
    for kind, magic, content in sections:
        size = (len(content) + 39) // 32 * 32
        refs += pack("<HHII", kind, 0, start, size)
        out += magic + pack("<I", size) + content.ljust(size - 8, b"\0")
        start += size
    head = b"CWAV" + pack("<HHIIHH", 0xFEFF, 0x40, 0x02010000, start, len(sections), 0) + refs
    return head.ljust(0x40, b"\0") + out


def bcwav_fixtures():
    import json, os

    rng = random.Random(15)
    samples = 14 * 40 + 9
    size = samples // 14 * 8 + 1 + (samples % 14 + 1) // 2
    random_coefs = lambda: [c for _ in range(8) for c in (rng.randint(-4096, 4096), rng.randint(-2048, 2048))]
    files = {
        "mono.bcwav": bcwav(2, [dsp_frames(rng, samples)[:size]], samples, coefs=[random_coefs()]),
        "stereo.bcwav": bcwav(2, [dsp_frames(rng, samples)[:size] for _ in "lr"], samples, loop=70,
                              coefs=[random_coefs() for _ in "lr"], rate=22050),
        "pcm8.bcwav": bcwav(0, [rng.randbytes(77) for _ in "lr"], 77, rate=8000),
        "pcm16.bcwav": bcwav(1, [rng.randbytes(2 * 50) for _ in range(3)], 50, loop=0, rate=44100),
    }
    lines = []
    for name, data in files.items():
        save(name, data)
        save(name + ".pcm", dsp_reference("vgmstream", name, data))
        out = subprocess.run([os.environ.get("VGMSTREAM_CLI", "vgmstream-cli"), "-m", "-I", OUT / name],
                             check=True, capture_output=True).stdout
        info = json.loads(out.splitlines()[0])
        loop = info.get("loopingInfo") or {"start": -1}
        lines.append((name, info["sampleRate"], info["channels"], info["numberOfSamples"], loop["start"]))
    fields("bcwav.fields", lines)


bcwav_fixtures()


# --- BCFNT --------------------------------------------------------------------------------------
# Written here, as no installed tool writes BCFNT. Read back by two other programs: `bcfnt2charset`
# of dnasdw's 3dsfont (commit a672464, built with -fpermissive; BCFNT2CHARSET names it), which writes
# the character of each glyph, and libctru's font.c (commit b6a1487; CTRU_FONT_DUMP names a 32-bit
# program that runs its fontFixPointers, fontGlyphIndexFromCodePoint, fontGetCharWidthInfo and
# fontCalcGlyphPos on the file from standard input, and prints one line "glyph left glyph_width
# advance sheet x y" for every glyph, then "#", then one line "code glyph" for every code).
def bcfnt(rng, alter, default, cells, sheets, widths, maps, format=11, grid=(4, 3), dims=(64, 64), bits=4):
    """A BCFNT. `widths` is a list of (first glyph, [(left, glyph, advance)]), `maps` a list of
    (first code, last code, method, data)."""
    block = lambda magic, body: magic + pack("<I", 8 + (len(body) + 3) // 4 * 4) + body.ljust((len(body) + 3) // 4 * 4, b"\0")
    size = dims[0] * dims[1] * bits // 8
    sheet_data = b"".join(rng.randbytes(size) for _ in range(sheets))
    tglp_head = pack("<BBbBIHHHHHHI", *cells, size, sheets, format, *grid, *dims, 0x80)
    tglp = block(b"TGLP", tglp_head.ljust(0x80 - 0x3C, b"\0") + sheet_data)
    # Pointers are to the contents of a block, which follows its 8 bytes.
    at = 0x14 + 0x20 + len(tglp)
    cwdh_at, blocks = [], []
    for i, (first, entries) in enumerate(widths):
        cwdh_at.append(at + 8)
        nxt = at + 8 + (8 + len(entries) * 3 + 3) // 4 * 4 + 8 if i < len(widths) - 1 else 0
        body = pack("<HHI", first, first + len(entries) - 1, nxt) + b"".join(pack("<bBb", *e) for e in entries)
        blocks.append(block(b"CWDH", body)); at += len(blocks[-1])
    cmap_at = []
    for i, (first, last, method, data) in enumerate(maps):
        cmap_at.append(at + 8)
        body = pack("<HHHH", first, last, method, 0)
        nxt = at + 8 + (12 + len(data) + 3) // 4 * 4 + 8 if i < len(maps) - 1 else 0
        blocks.append(block(b"CMAP", body + pack("<I", nxt) + data)); at += len(blocks[-1])
    finf = block(b"FINF", pack("<BbHbBbBIIIBBBx", 1, 20, alter, *default, 1, 0x3C, cwdh_at[0], cmap_at[0], 20, 18, 16))
    body = finf + tglp + b"".join(blocks)
    return b"CFNT" + pack("<HHIII", 0xFEFF, 0x14, 0x03000000, 0x14 + len(body), 2 + len(blocks)) + body


def bcfnt_fixtures():
    import os

    def random_widths(first, count):
        return first, [(rng.randint(-3, 3), rng.randint(0, 12), rng.randint(0, 14)) for _ in range(count)]

    import collections

    rng = random.Random(16)
    table = pack("<16H", *[0xFFFF if i % 5 == 3 else 40 + i % 9 for i in range(16)])
    scan = pack("<H", 3) + b"".join(pack("<HH", *pair) for pair in [(0x3042, 7), (0x3041, 9), (0x30A2, 12)])
    maps = [(0x20, 0x2F, 0, pack("<H", 1)), (0x30, 0x3F, 1, table), (0x3040, 0x30FF, 2, scan)]
    # The second value says whether the maps are disjoint, which bcfnt2charset needs: it writes
    # every map, where libctru (and the game) use the first that has the code.
    files = {
        # Three kinds of map, and two width blocks.
        "maps.bcfnt": (bcfnt(rng, 5, (1, 9, 10), (12, 14, 11, 12), 4, [random_widths(0, 10), random_widths(20, 15)], maps), True),
        "overlap.bcfnt": (bcfnt(rng, 5, (1, 9, 10), (12, 14, 11, 12), 4, [random_widths(0, 30)],
                                maps + [(0x28, 0x35, 0, pack("<H", 20))]), False),
        "la4.bcfnt": (bcfnt(rng, 0xFFFF, (0, 8, 9), (7, 9, 8, 8), 1, [random_widths(0, 12)],
                            [(0x41, 0x4C, 0, pack("<H", 0))], format=9, grid=(4, 3), dims=(40, 32), bits=8), True),
        "rgba8.bcfnt": (bcfnt(rng, 3, (-2, 6, 4), (10, 10, 9, 10), 2, [random_widths(0, 6), random_widths(6, 6)],
                              [(0xFF, 0x10F, 0, pack("<H", 2)), (0x1000, 0x1003, 1, pack("<4H", 0, 1, 0xFFFF, 4))],
                              format=0, grid=(3, 2), dims=(36, 24), bits=32), True),
    }
    for name, (data, disjoint) in files.items():
        save(name, data)
        if disjoint:
            subprocess.run([os.environ["BCFNT2CHARSET"], OUT / name, OUT / (name + ".charset")], check=True)
        out = subprocess.run([os.environ["CTRU_FONT_DUMP"]], input=data, check=True, capture_output=True).stdout.decode()
        glyphs, codes = out.split("#\n")
        # Only the codes that have a glyph of their own: the others give the alternate glyph.
        default = collections.Counter(int(line.split()[1]) for line in codes.splitlines()).most_common(1)[0][0]
        own = [line for line in codes.splitlines() if int(line.split()[1]) != default]
        save(name + ".ctru", (glyphs + "#\n" + "\n".join(own) + "\n").encode())


bcfnt_fixtures()


# --- CBMD ---------------------------------------------------------------------------------------
# Written here, as no installed tool writes a CBMD. The 3dstool banner reader (commit 3771ae9, the
# `CBanner` class and its LZ77 code built with a 5-line main, BANNER_REF names the program; it is
# what `3dstool -x` runs on a banner) reads each file back: the models it writes must be the ones
# put in, and the sound it writes must be the CWAV. Uses bcwav from the BCWAV section.
def cbmd(models, sound, order=None):
    """A CBMD. `models` is a list of (slot, data), written in the order of `order` (default: as given)."""
    import nlzss11

    offsets, body = [0] * 31, b""
    for slot, data in [models[i] for i in (order or range(len(models)))]:
        offsets[slot] = 0x88 + len(body)
        body += bytes(nlzss11.compress(data))
    body = body.ljust((len(body) + 31) // 32 * 32, b"\0")
    return b"CBMD" + pack("<I31II", 0, *offsets, 0x88 + len(body)) + body + sound


def cbmd_fixtures():
    import os

    rng = random.Random(17)
    # Text-like models, so that LZ11 finds matches, and one that it cannot compress.
    text = lambda n: b"".join(rng.choice([b"CGFX ", b"banner ", b"model ", b"\0\0\0\0", b"tex\x01\x02"]) for _ in range(n))
    sound = (OUT / "mono.bcwav").read_bytes()
    files = {
        "one.cbmd": ([(0, text(300))], sound, None),
        # Out of order, so that a model ends at the next offset that is bigger and not at the next one written.
        "many.cbmd": ([(0, text(200)), (3, rng.randbytes(90)), (9, text(120)), (30, text(60))], sound, [2, 0, 3, 1]),
        "silent.cbmd": ([(0, text(40)), (16, text(41))], b"", None),
    }
    for name, (models, wave, order) in files.items():
        data = save(name, cbmd(models, wave, order))
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run([os.environ["BANNER_REF"], OUT / name, tmp], check=True, stdout=subprocess.DEVNULL)
            for slot, model in models:
                assert (pathlib.Path(tmp) / f"banner{slot}.bcmdl").read_bytes() == model
                save(f"{name}.{slot}", model)
            assert (pathlib.Path(tmp) / "banner.bcwav").read_bytes() == wave


cbmd_fixtures()


# --- BCLYT --------------------------------------------------------------------------------------
# Written here, as no installed tool writes a BCLYT. Read back by the CLYT reader of EveryFileExplorer
# (Gericom, commit f9f00d1, 2015, no licence given), built without its drawing code (EFE_CLYT_DUMP
# names a program that runs that reader unchanged on every file of a folder and writes what it read,
# one line per item, with floats as their bits). The tests print the same lines from this crate's
# reader and compare. Only what that reader can take is written: no texture combiner stages, alpha
# test or blend mode in a material.
def bclyt(sections):
    """A BCLYT from (letters, body) pairs; every body is padded to 4 bytes."""
    body = b""
    for magic, data in sections:
        data = data.ljust((len(data) + 3) // 4 * 4, b"\0")
        body += magic + pack("<I", 8 + len(data)) + data
    return b"CLYT" + pack("<HHIIHH", 0xFEFF, 0x14, 0x02020000, 0x14 + len(body), len(sections), 0) + body


def bclyt_names(names):
    """A `txl1` or `fnl1` body: the count, the offsets from the end of the count, the names."""
    offsets, text = [], b""
    for name in names:
        offsets.append(4 * len(names) + len(text))
        text += name + b"\0"
    return pack("<I", len(names)) + pack(f"<{len(names)}I", *offsets) + text


def bclyt_material(name, textures=(), matrices=(), generators=(), rgba=0):
    flags = len(textures) | len(matrices) << 2 | len(generators) << 4
    data = name.ljust(20, b"\0") + bytes([rgba] * 4) + b"".join(bytes([0x10 * i + rgba] * 4) for i in range(6))
    data += pack("<I", flags)
    for index, wrap_s, min_filter, wrap_t, mag_filter in textures:
        data += pack("<HBB", index, wrap_s | min_filter << 2, wrap_t | mag_filter << 2)
    for move, turn, scale in matrices:
        data += pack("<2ff2f", *move, turn, *scale)
    for kind, source in generators:
        data += pack("<BBH", kind, source, 0)
    return data


def bclyt_pane(name, flags=1, origin=4, alpha=255, extra=0, user=b"", at=(0, 0, 0), turn=(0, 0, 0), scale=(1, 1), size=(16, 16)):
    return pack("<4B", flags, origin, alpha, extra) + name.ljust(16, b"\0") + user.ljust(8, b"\0") + pack("<3f3f2f2f", *at, *turn, *scale, *size)


def bclyt_fixtures():
    import os

    corners = lambda *c: b"".join(bytes(x) for x in c)
    coords = lambda n: b"".join(pack("<8f", *[n + i / 8 for i in range(8)]) for _ in range(1))
    picture = bclyt_pane(b"pic", at=(10, -20, 0.5), size=(64, 32), user=b"ud") + corners((255, 0, 0, 255), (0, 255, 0, 200), (0, 0, 255, 100), (1, 2, 3, 4))
    picture += pack("<HH", 2, 2) + coords(0) + coords(1)
    # A text: 40 bytes of fields, then the string, as UTF-16 with its end.
    text = "Hi \u00dc\u3042".encode("utf-16-le") + b"\0\0"
    textbox = bclyt_pane(b"text", origin=3, alpha=128, size=(120, 20)) + pack("<HHHHBBBBI", 6, 5, 1, 0, 2, 1, 4, 0, 0x4C + 0x28) + bytes([255, 255, 255, 255, 0, 0, 0, 128])
    textbox += pack("<2f2f", 20, 22, 0.5, 1.5) + text
    window = bclyt_pane(b"win", origin=0, size=(100, 50)) + pack("<4H4HBBHII", 16, 16, 16, 32, 8, 8, 8, 8, 1, 1 | 2 << 2, 0, 0x4C + 28, 0x4C + 28 + 52)
    window += corners((9, 9, 9, 9), (8, 8, 8, 8), (7, 7, 7, 7), (6, 6, 6, 6)) + pack("<HH", 3, 1) + pack("<8f", 0, 0, 1, 0, 0, 1, 1, 1) + pack("<I", 0x4C + 28 + 52 + 4) + pack("<HBB", 2, 3, 0)
    group = lambda name, panes: name.ljust(16, b"\0") + pack("<I", len(panes)) + b"".join(p.ljust(16, b"\0") for p in panes)
    materials = [
        bclyt_material(b"none"),
        bclyt_material(b"one", textures=[(1, 1, 1, 2, 0)], rgba=7),
        bclyt_material(b"three", textures=[(0, 0, 0, 0, 0), (2, 2, 1, 1, 1), (1, 1, 0, 2, 1)], matrices=[((1, 2), 0.5, (3, 4)), ((-1, -2), 90, (1, 1))],
                       generators=[(0, 0), (0, 1)], rgba=9),
    ]
    offsets, at = [], 12 + 4 * len(materials)
    for m in materials:
        offsets.append(at)
        at += (len(m) + 3) // 4 * 4
    files = {
        "layout.bclyt": bclyt([
            (b"lyt1", pack("<Iff", 0, 400, 240)),
            (b"txl1", bclyt_names([b"a.bclim", b"bb.bclim", b"ccc.bclim"])),
            (b"fnl1", bclyt_names([b"font.bcfnt", b"other.bcfnt"])),
            (b"mat1", pack("<I", len(materials)) + pack(f"<{len(materials)}I", *offsets) + b"".join(m.ljust((len(m) + 3) // 4 * 4, b"\0") for m in materials)),
            (b"pan1", bclyt_pane(b"root", flags=5, origin=0, size=(400, 240), user=b"ROOT")),
            (b"pas1", b""),
            (b"pic1", picture),
            (b"txt1", textbox),
            (b"bnd1", bclyt_pane(b"bounds", flags=0, origin=8, size=(5, 6))),
            (b"pan1", bclyt_pane(b"parts", origin=1)),
            (b"pas1", b""),
            (b"wnd1", window),
            (b"pae1", b""),
            (b"pae1", b""),
            (b"usd1", b"\1\2\3\4\5\6\7\x08"),
            (b"grp1", group(b"root", [b"pic", b"text"])),
            (b"grs1", b""),
            (b"grp1", group(b"first", [])),
            (b"grp1", group(b"second", [b"bounds"])),
            (b"grs1", b""),
            (b"grp1", group(b"inner", [b"win", b"parts", b"root"])),
            (b"gre1", b""),
            (b"gre1", b""),
        ]),
        "minimal.bclyt": bclyt([
            (b"lyt1", pack("<Iff", 1, 320, 240)),
            (b"pan1", bclyt_pane(b"only")),
            (b"grp1", group(b"all", [b"only"])),
        ]),
    }
    with tempfile.TemporaryDirectory() as tmp:
        folder = pathlib.Path(tmp) / "in"
        folder.mkdir()
        for name, data in files.items():
            save(name, data)
            (folder / name).write_bytes(data)
        subprocess.run(["dotnet", os.environ["EFE_CLYT_DUMP"], folder, pathlib.Path(tmp) / "out"], check=True, stdout=subprocess.DEVNULL)
        for name in files:
            dump = (pathlib.Path(tmp) / "out" / (pathlib.Path(name).stem + ".efe")).read_bytes()
            assert not dump.startswith(b"ERROR"), name
            save(name + ".efe", dump)


bclyt_fixtures()
