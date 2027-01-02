"""NSBTX."""

import random
from struct import pack

import ndspy.color

from .common import save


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
