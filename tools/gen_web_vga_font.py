"""Generate web/www/fonts/vga-8x16.woff, the font of the browser page's
Turbo Vision theme (web/www/theme-tv.css), from the VGA ROM font that
rust-dos draws text with.

    python tools/gen_web_vga_font.py

It needs fontTools (pip install fonttools). The glyphs are those of
src/video/assets/IBM_VGA_8x16.bin, at the characters of code page 437,
and the 8x16 ones of CPIDOS_glyphs.bin for the letters code page 437
lacks, which file names and labels can have (src/video/assets/README.md
says where both come from). Two characters of the page are in neither and
are drawn here. Each pixel is a square of PIXEL units, and the outlines
run around whole shapes, so no seams show between pixels at any size.
"""

import os

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASSETS = os.path.join(ROOT, "src", "video", "assets")
OUT = os.path.join(ROOT, "web", "www", "fonts", "vga-8x16.woff")
NAME = "Rust-DOS VGA 8x16"

WIDTH, HEIGHT = 8, 16
PIXEL = 128
# The ROM font's letters stand on the 12th row.
ASCENT = 12

# Code page 437's glyphs below the space.
CONTROL = "\0☺☻♥♦♣♠•◘○◙♂♀♪♫☼►◄↕‼¶§▬↨↑↓→←∟↔▲▼"

# The page's own characters: the ellipsis, and the Backspace key's sign.
DRAWN = {
    "…": [0] * 10 + [0b11011011] * 2 + [0] * 4,
    "⌫": [0] * 4
    + [0b00111111, 0b01000001, 0b10010101, 0b10001001]
    + [0b10010101, 0b01000001, 0b00111111]
    + [0] * 5,
}


def read(name):
    with open(os.path.join(ASSETS, name), "rb") as f:
        return f.read()


def glyphs():
    """The rows of each character's glyph."""
    found = dict(DRAWN)
    # Each a character (16 bits) and its 8x8, 8x14 and 8x16 glyphs.
    extra = read("CPIDOS_glyphs.bin")
    size = 2 + 8 + 14 + 16
    for at in range(0, len(extra), size):
        char = chr(int.from_bytes(extra[at : at + 2], "little"))
        # Browsers show a soft hyphen only where a line breaks at it.
        if char != "\u00ad":
            found[char] = extra[at + size - HEIGHT : at + size]
    rom = read("IBM_VGA_8x16.bin")
    for code in range(1, 256):
        if code < 0x20:
            char = CONTROL[code]
        elif code == 0x7F:
            char = "⌂"
        else:
            char = bytes([code]).decode("cp437")
        found[char] = rom[code * HEIGHT : (code + 1) * HEIGHT]
    return found


def outlines(rows):
    """The closed outlines around the glyph's set pixels, as lists of
    (column, row) corners with the set pixels on the right, as TrueType
    fills them."""

    def is_set(x, y):
        return 0 <= x < WIDTH and 0 <= y < HEIGHT and rows[y] >> (7 - x) & 1

    # The pixels' edges that have a clear pixel on the other side, by the
    # corner they start at. Rows count down.
    edges = {}
    for y in range(HEIGHT):
        for x in range(WIDTH):
            if not is_set(x, y):
                continue
            for beside, start, end in (
                ((x, y - 1), (x, y), (x + 1, y)),
                ((x + 1, y), (x + 1, y), (x + 1, y + 1)),
                ((x, y + 1), (x + 1, y + 1), (x, y + 1)),
                ((x - 1, y), (x, y + 1), (x, y)),
            ):
                if not is_set(*beside):
                    edges.setdefault(start, []).append(end)

    found = []
    while edges:
        first = at = next(iter(edges))
        path = []
        while True:
            ends = edges[at]
            # Two edges start where two pixels touch at a corner: either
            # one closes an outline.
            to = ends.pop()
            if not ends:
                del edges[at]
            path.append(at)
            at = to
            if at == first:
                break
        # Only the corners where the outline turns.
        corners = [
            p
            for before, p, after in zip(path[-1:] + path[:-1], path, path[1:] + path[:1])
            if (p[0] - before[0], p[1] - before[1]) != (after[0] - p[0], after[1] - p[1])
        ]
        found.append(corners)
    return found


def draw(rows):
    pen = TTGlyphPen(None)
    for corners in outlines(rows):
        points = [(x * PIXEL, (ASCENT - y) * PIXEL) for x, y in corners]
        pen.moveTo(points[0])
        for point in points[1:]:
            pen.lineTo(point)
        pen.closePath()
    return pen.glyph()


def main():
    chars = dict(sorted(glyphs().items()))
    # What a browser shows for a character of the font's range that it
    # lacks comes from the next font, so .notdef stays empty.
    names = {char: f"uni{ord(char):04X}" for char in chars}
    drawn = {".notdef": draw([0] * HEIGHT)}
    drawn.update((names[char], draw(rows)) for char, rows in chars.items())

    font = FontBuilder(HEIGHT * PIXEL, isTTF=True)
    font.setupGlyphOrder(list(drawn))
    font.setupCharacterMap({ord(char): name for char, name in names.items()})
    font.setupGlyf(drawn)
    lsb = font.font["glyf"]
    font.setupHorizontalMetrics(
        {name: (WIDTH * PIXEL, getattr(lsb[name], "xMin", 0)) for name in drawn}
    )
    ascent, descent = ASCENT * PIXEL, (HEIGHT - ASCENT) * PIXEL
    font.setupHorizontalHeader(ascent=ascent, descent=-descent)
    font.setupOS2(
        sTypoAscender=ascent,
        sTypoDescender=-descent,
        sTypoLineGap=0,
        usWinAscent=ascent,
        usWinDescent=descent,
    )
    font.setupNameTable(
        {
            "copyright": "Glyphs from rust-dos's src/video/assets; see THIRD-PARTY-NOTICES",
            "familyName": NAME,
            "styleName": "Regular",
            "licenseDescription": "GNU General Public License, version 2 or later",
        }
    )
    font.setupPost(isFixedPitch=1)
    # The same bytes from every run.
    font.font.recalcTimestamp = False
    font.font["head"].created = font.font["head"].modified = 0
    font.font.flavor = "woff"
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    font.save(OUT)
    print(f"{len(chars)} characters, {os.path.getsize(OUT)} bytes: {OUT}")


if __name__ == "__main__":
    main()
