#!/usr/bin/env python3
"""Writes the logo and its variations to brand/.

    pip install fonttools==4.60.1 brotli==1.1.0
    python3 tools/make_brand.py

The logo is pixel art: a cartridge of 33 by 42 pixels with a cat behind it. The name is set in Pixelify Sans Bold (SIL
Open Font License, web/pixelify-sans.LICENSE) and written as outlines, so the files need no font.
"""
import pathlib

from fontTools.misc.transform import Transform
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

NAME = "cartnip"
ROOT = pathlib.Path(__file__).parent.parent
OUT = ROOT / "brand"
FONT = TTFont(ROOT / "web/pixelify-sans.woff2")

INK, PAPER, MINT = "#1d1a26", "#ffffff", "#a5dbad"
COLORS = {
    "d": "#8f1019",  # outline
    "r": "#e5202a",
    "m": "#c01822",  # red in the shade
    "h": "#ff7f7a",  # red in the light
    "k": "#4a0810",  # pupils
    "w": PAPER,
    "s": "#d3cfdb",  # shade on the label
    "p": "#f4c35a",  # contacts and eyes
    "q": "#d1953a",  # contacts in the shade
    "l": "#9bd6a3",
    "g": "#6db57f",
    "v": "#35744d",
}
WIDTH, HEIGHT = 33, 42

# The left half of the cat, from its ears to its chin: the column of the first letter, and the letters up to the middle.
CAT = [
    (11, "d"), (10, "drd"), (10, "drrd"), (10, "drrrddd"), (10, "drrrrrr"), (10, "drrrrrr"), (10, "drrprrr"),
    (9, "drrpkprr"), (9, "drrpkprr"), (9, "drrrrrrr"), (8, "dddrrrrrr"),
]
TAIL = [(28, 4, "dd"), (27, 5, "drrd"), (26, 6, "drrrd"), (26, 7, "drrd"), (26, 8, "drd"), (26, 9, "drd"), (26, 10, "drd")]
LEAF = """
...........vvvv
........vvvllvv
......vvlllvvgv
.....vlllllvggv
...vvllvlvvgggv
...vlllvlvggggv
..vllllvvvvvgv.
..vlvllvgggggv.
..vllvvggggvv..
..vllvvvvvggv..
..vlvggggggv...
..vvgggggvv....
.vv.vvvvv......
vv.............
""".split()
FACE = """
..dd.......dd..
..ddd.....ddd..
..ddddddddddd..
..ddddddddddd..
d.dddwdddwddd.d
.dddwdddddwddd.
..dddwdddwddd..
ddddddddddddddd
..ddddddddddd..
...ddddddddd...
""".split()


class Grid(dict):
    """Pixels by column and row."""

    def box(self, x, y, width, height, color):
        for i in range(x, x + width):
            for j in range(y, y + height):
                self[i, j] = color

    def row(self, x, y, letters):
        for i, letter in enumerate(letters):
            if letter != ".":
                self[x + i, y] = letter

    def mirrored(self, x, y, letters):
        self.row(x, y, letters)
        self.row(WIDTH - x - len(letters), y, letters[::-1])

    def svg(self, color=None):
        """Rectangles as wide as they go, one path for each colour."""
        paths = {}
        for (x, y), letter in sorted(self.items(), key=lambda p: (p[0][1], p[0][0])):
            if letter == self.get((x - 1, y)):
                continue
            end = x
            while self.get((end, y)) == letter:
                end += 1
            paths.setdefault(color or COLORS[letter], []).append(f"M{x} {y}h{end - x}v1h-{end - x}z")
        drawn = "\n".join(f'<path fill="{c}" d="{"".join(d)}"/>' for c, d in paths.items())
        return f'<g shape-rendering="crispEdges">\n{drawn}\n</g>'


def head():
    grid = Grid()
    for y, (x, letters) in enumerate(CAT):
        grid.mirrored(x, y, letters)
    return grid


def cartridge(art, cat=True):
    grid = head() if cat else Grid()
    if cat:
        for x, y, letters in TAIL:
            grid.row(x, y, letters)
    # The case: an outline with a notch on each side, and a narrower end.
    for y in range(11, HEIGHT):
        inset = {11: 2, 12: 1, 39: 1, 40: 2, 41: 3}.get(y, 1 if 18 <= y <= 21 else 0)
        grid.box(inset, y, WIDTH - 2 * inset, 1, "d")
        if 11 < y < HEIGHT - 1:
            grid.box(inset + 1, y, WIDTH - 2 * inset - 2, 1, "r")
            grid[WIDTH - 2 - inset, y] = "m"
            if y < 36:
                grid[inset + 1, y] = "h"
    grid.box(3, 12, WIDTH - 6, 1, "h")
    # The label.
    grid.box(4, 15, 25, 20, "d")
    grid.box(5, 16, 23, 18, "w")
    grid.box(27, 17, 1, 17, "s")
    grid.box(6, 33, 22, 1, "s")
    for x, y in [(4, 15), (28, 15), (4, 34), (28, 34)]:
        grid[x, y] = "r"
    for y, letters in enumerate(art):
        grid.row(5 + (22 - len(letters)) // 2, 16 + (17 - len(art)) // 2 + y, letters)
    # The contacts.
    grid.box(6, 36, 21, 5, "d")
    for x in range(8, 26, 2):
        grid.box(x, 37, 1, 3, "p")
        grid[x, 37] = "q"
    for x in (1, 2, 3, 4, 5, 27, 28, 29, 30, 31):
        for y in range(36, 41):
            if grid.get((x, y)) == "r":
                grid[x, y] = "m"
    if cat:
        for x in (8, 22):
            grid.box(x - 1, 10, 5, 4, "d")
            grid.box(x, 11, 3, 2, "r")
            del grid[x - 1, 10], grid[x + 3, 10]
            grid[x - 1, 13] = grid[x + 3, 13] = "r"
        # What was behind the corners of the paws.
        grid[11, 10] = grid[21, 10] = "r"
    return grid


def cut(grid):
    """One colour: gaps for what is light, and for the line between the cat and the cartridge."""
    line = {at for at, letter in grid.items() if letter == "d" and 10 <= at[1] <= 13 and 6 <= at[0] <= 26}
    return Grid({at: "r" for at, letter in grid.items() if letter in "drmhklgv" and at not in line})


def small():
    """The head of the cat alone, for 16 pixels."""
    grid = head()
    for y in (10,):
        for x in range(WIDTH):
            grid.pop((x, y), None)
        grid.box(10, y, 13, 1, "d")
    return Grid({(x - 9, y + 3): letter for (x, y), letter in grid.items()})


def svg(box, body):
    w, h = box
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:g} {h:g}" role="img" aria-label="{NAME}">\n'
            f"<title>{NAME}</title>\n{body}\n</svg>\n")


def name(x, y, height, color):
    """The name, with the bottom of its letters (without the tail of the p) at y. Gives its width too."""
    glyphs, cmap = FONT.getGlyphSet(), FONT.getBestCmap()
    bounds = BoundsPen(glyphs)
    glyphs[cmap[ord("t")]].draw(bounds)
    scale, pen, at = height / bounds.bounds[3], SVGPathPen(glyphs, lambda v: f"{v:.1f}".rstrip("0").rstrip(".")), x
    for letter in NAME:
        glyph = glyphs[cmap[ord(letter)]]
        glyph.draw(TransformPen(pen, Transform(scale, 0, 0, -scale, at, y)))
        at += glyph.width * scale
    return f'<path fill="{color}" d="{pen.getCommands()}"/>', at - x


def place(body, x, y, pixel):
    return f'<g transform="translate({x:g} {y:g}) scale({pixel:g})">\n{body}\n</g>'


def main():
    OUT.mkdir(exist_ok=True)
    for old in OUT.glob("*.svg"):
        old.unlink()
    grid = cartridge(LEAF)
    full = grid.svg()
    square = lambda body: svg((44, 44), place(body, 5, 1, 1))
    files = {
        "mark": square(full),
        "mark-cat": square(cartridge(FACE).svg()),
        "mark-small": svg((16, 16), place(small().svg(), 1, 0, 1)),
        "mark-black": square(cut(grid).svg(INK)),
        "mark-white": square(cut(grid).svg(PAPER)),
        "cartridge": svg((WIDTH, HEIGHT), full),
    }
    for suffix, color in [("", INK), ("-dark", PAPER)]:
        _, width = name(0, 0, 150, color)
        files["wordmark" + suffix] = svg((width + 20, 220), name(10, 160, 150, color)[0])
        files["logo" + suffix] = svg((250 + width, 272), place(full, 10, 10, 6) + "\n" + name(240, 222, 150, color)[0])
        _, width = name(0, 0, 84, color)
        files["logo-stacked" + suffix] = svg((560, 560), place(full, 148, 16, 8) + "\n"
                                             + name((560 - width) / 2, 480, 84, color)[0])
    for key, color in [("avatar", MINT), ("avatar-dark", INK)]:
        files[key] = svg((512, 512), f'<rect width="512" height="512" fill="{color}"/>\n' + place(full, 107, 67, 9))
    _, width = name(0, 0, 130, INK)
    left = (1280 - 330 - width) / 2
    files["social"] = svg((1280, 640), f'<rect width="1280" height="640" fill="{MINT}"/>\n' + place(full, left, 152, 8)
                          + "\n" + name(left + 330, 400, 130, INK)[0])
    for key, text in files.items():
        (OUT / f"{key}.svg").write_text(text, encoding="utf-8", newline="\n")
    print(f"{len(files)} files in {OUT}")


if __name__ == "__main__":
    main()
