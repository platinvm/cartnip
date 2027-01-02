#!/usr/bin/env python3
"""Writes the logo and its variations to brand/.

    pip install fonttools==4.60.1 brotli==1.1.0
    python3 tools/make_brand.py

The name is set in Pixelify Sans Bold (SIL Open Font License, web/pixelify-sans.LICENSE) and written as
outlines, so the files need no font.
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

RED, DARK_RED = "#e5202a", "#b8141d"
GREEN, LIGHT, VEIN = "#79bf8b", "#9bd6a3", "#4b9468"
GOLD = "#f0bd4f"
INK, PAPER = "#1d1a26", "#ffffff"

# The mark fills a square of 512.
CARD = ("M80 58H414A26 26 0 0 1 440 84V418A26 26 0 0 1 414 444H80A26 26 0 0 1 54 418V84A26 26 0 0 1 80 58Z")
# The same card with the end that goes into the console, and its contacts.
LONG_CARD = ("M80 58H414A26 26 0 0 1 440 84V424A16 16 0 0 1 424 440H414V484A18 18 0 0 1 396 502H98A18 18 0 0 1 80 484V440H70"
             "A16 16 0 0 1 54 424V84A26 26 0 0 1 80 58Z")
PINS = "".join(f"M{x} 450h17v36h-17z" for x in range(124, 390, 28))
HOLES = [(95, 99), (399, 403)]
LEAF = ("M94 385C62 335 58 265 92 197L112 207C118 175 136 143 164 114L177 130C197 97 226 68 260 43L270 60"
        "C295 40 322 30 350 24L357 36C392 22 436 18 476 22C480 62 478 103 474 144L457 142C468 176 467 210 456 243"
        "L425 246C423 276 411 301 394 325L375 323C363 353 343 380 314 408L304 394C272 436 184 436 118 408"
        "L82 470C76 481 64 484 55 478C46 473 43 462 49 452Z")
# The half of the leaf below the midrib.
SHADE = ("M94 385L476 22C480 62 478 103 474 144L457 142C468 176 467 210 456 243L425 246C423 276 411 301 394 325"
         "L375 323C363 353 343 380 314 408L304 394C272 436 184 436 118 408L82 470C76 481 64 484 55 478Z")
VEINS = [
    "M55 478C98 400 150 340 214 276C300 190 388 104 476 22C396 112 312 200 228 288C166 352 110 414 74 480Z",
    "M153 348C136 312 128 268 138 222C142 266 150 300 166 335Z",
    "M150 350C196 372 244 374 292 356C246 366 200 362 160 340Z",
    "M258 236C240 196 240 156 252 116C252 158 258 192 272 222Z",
    "M328 164C322 140 326 116 338 94C336 118 338 136 344 150Z",
    "M326 166C356 178 390 176 420 160C390 166 362 164 338 154Z",
    "M300 196C326 246 366 248 402 226C372 234 342 228 316 180Z",
]
# A cat's head, which is also the hole in the leaf.
CAT = ("M200 186C201 179 208 177 214 182L238 203C250 200 266 200 278 203L302 182C308 177 315 179 316 186L321 232"
       "C337 268 322 316 258 316C194 316 179 268 195 232Z")

PIXEL_COLORS = {"r": RED, "d": DARK_RED, "l": LIGHT, "g": GREEN, "v": VEIN, "w": PAPER, "p": GOLD}
PIXELS = """
................dddddd..
.............dddllllvd..
..rrrrrrrrdddlllllvvgd..
.rrrrrrrddlllllllvgggd..
.rrwwrddlllllllvvggggd..
.rrwwrdlllvllllvgggggd..
.rrrrdlldlvllldgggggd...
.rrrddlldddldddggggggd..
.rrddllldwdddwdggggggd..
.rrdllvldwwwwwdgggvggd..
.rrdllvldwwwwwdgvvgggd..
.rrdllvldwwwwwdggggdd...
.rrdlllvdwwwwwdgggggd...
.rrdlllvvdddddgggggddr..
.rrdllllvvggggggggdrrr..
.rrddllvgggggggggddrrr..
.rrrdlvvvvggggvvgdrrrr..
.rrrdvvggvvvvvgggdrrrr..
.rrrdvgggggggggddrwwrr..
.rrdvdddgggggddrrrwwrr..
.rddvdrrddddddrrrrrrrr..
.dvvdrrrrrrrrrrrrrrrr...
.ddddrprprprprprprprr...
..rrrrprprprprprprprr...
""".split()


def svg(box, body, title):
    w, h = box
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:g} {h:g}" role="img" aria-label="{title}">\n'
            f"<title>{title}</title>\n{body}\n</svg>\n")


def paths(shapes):
    return "".join(f'<path d="{d}"/>' for d in shapes)


def mark(veins=True, outline=18, pins=True):
    line = f'stroke="{DARK_RED}" stroke-width="{outline}" stroke-linejoin="round"'
    holes = "".join(f'<circle cx="{x}" cy="{y}" r="15"/>' for x, y in HOLES)
    parts = [f'<path fill="{RED}" d="{LONG_CARD if pins else CARD}"/>', f'<g fill="{PAPER}">{holes}</g>',
             f'<path fill="{LIGHT}" d="{LEAF}"/>', f'<path fill="{GREEN}" d="{SHADE}"/>']
    if pins:
        parts[1:1] = [f'<path fill="{DARK_RED}" d="M112 441H405V494H112Z"/>', f'<path fill="{GOLD}" d="{PINS}"/>']
    if veins:
        parts.append(f'<g fill="{VEIN}">{paths(VEINS)}</g>')
    parts.append(f'<path fill="none" {line} d="{LEAF}"/>')
    parts.append(f'<path fill="{PAPER}" {line} d="{CAT}"/>')
    return "\n".join(parts)


def mono(color):
    """One colour: the leaf stands off the card by a gap, and the cat and the holes are cut out."""
    holes = "".join(f'<circle cx="{x}" cy="{y}" r="15"/>' for x, y in HOLES)
    gap = 'stroke="#000" stroke-width="36" stroke-linejoin="round"'
    return (f'<mask id="card"><path fill="#fff" d="{LONG_CARD}"/><path d="{PINS}"/><path {gap} d="{LEAF}"/>{holes}</mask>\n'
            f'<mask id="leaf"><path fill="#fff" d="{LEAF}"/><path d="{CAT}"/>{paths(VEINS[1:])}</mask>\n'
            f'<g fill="{color}"><path mask="url(#card)" d="{LONG_CARD}"/><path mask="url(#leaf)" d="{LEAF}"/></g>')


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


def pixels():
    """The mark on a grid of 24: each letter is a colour."""
    rects = []
    for y, row in enumerate(PIXELS):
        x = 0
        while x < len(row):
            end = x
            while end < len(row) and row[end] == row[x]:
                end += 1
            if row[x] != ".":
                rects.append(f'<rect x="{x}" y="{y}" width="{end - x}" height="1" fill="{PIXEL_COLORS[row[x]]}"/>')
            x = end
    return "\n".join(['<g shape-rendering="crispEdges">', *rects, "</g>"])


def place(body, x, y, size):
    return f'<g transform="translate({x:g} {y:g}) scale({size / 512:g})">\n{body}\n</g>'


def main():
    OUT.mkdir(exist_ok=True)
    files = {"mark": svg((512, 512), mark(), NAME), "mark-small": svg((512, 512), mark(False, 26, False), NAME),
             "mark-plain": svg((512, 512), mark(pins=False), NAME),
             "mark-pixel": svg((24, 24), pixels(), NAME),
             "mark-black": svg((512, 512), mono(INK), NAME), "mark-white": svg((512, 512), mono(PAPER), NAME)}
    for suffix, color in [("", INK), ("-dark", PAPER)]:
        _, width = name(0, 0, 150, color)
        files["wordmark" + suffix] = svg((width + 20, 220), name(10, 160, 150, color)[0], NAME)
        files["logo" + suffix] = svg((304 + width, 280), place(mark(), 10, 10, 260) + "\n"
                                     + name(294, 200, 150, color)[0], NAME)
        _, width = name(0, 0, 84, color)
        files["logo-stacked" + suffix] = svg((560, 560), place(mark(), 90, 10, 380) + "\n"
                                             + name((560 - width) / 2, 505, 84, color)[0], NAME)
    for key, color in [("avatar", "#fdf6e9"), ("avatar-dark", INK)]:
        files[key] = svg((512, 512), f'<rect width="512" height="512" fill="{color}"/>\n' + place(mark(), 66, 66, 380), NAME)
    _, width = name(0, 0, 118, INK)
    dots = "".join(f'<rect x="{x}" y="{y}" width="8" height="8"/>' for x in range(36, 1280, 80) for y in range(36, 640, 80))
    files["social"] = svg((1280, 640), f'<rect width="1280" height="640" fill="#fdf6e9"/>\n<g fill="#efe2c8">{dots}</g>\n'
                          + place(mark(), (1280 - 370 - width) / 2, 155, 330) + "\n"
                          + name((1280 - 370 - width) / 2 + 370, 372, 118, INK)[0], NAME)
    for key, text in files.items():
        (OUT / f"{key}.svg").write_text(text, encoding="utf-8", newline="\n")
    print(f"{len(files)} files in {OUT}")


if __name__ == "__main__":
    main()
