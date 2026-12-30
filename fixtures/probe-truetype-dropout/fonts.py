#!/usr/bin/env python3
"""The probe's own fonts, and the list of what it draws.

    python fonts.py REPOSITORY OUT

writes to the folder OUT 24 fonts with the same thin shapes, that differ
in what their programs ask of the scan converter, a copy of each of the
Liberation fonts that rust-dos has under an 8.3 name, and LIST.TXT. Needs fontTools.

The em of the shapes' fonts is 1024 units: at 16 pixels to the em a unit
is a 64th of a pixel, which is what the rasterizer counts in. Every
second glyph has an instruction that does nothing, since a rasterizer
could treat a glyph without instructions in another way.
"""

import pathlib
import random
import shutil
import sys

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import newTable
from fontTools.ttLib.tables.ttProgram import Program

CODES = [c for c in range(0x21, 0x7F)] + [c for c in range(0xA1, 0x100)]
CP1252 = {c: ord(bytes([c]).decode("cp1252")) for c in CODES}

# The name of each font's file and the values it gives SCANCTRL and then
# SCANTYPE, in the order it does.
FONTS = {
    "NONE": (None, []),
    "OFF": (0, [1]),
    "T0": (511, [0]),
    "T1": (511, [1]),
    "T2": (511, [2]),
    "T3": (511, [3]),
    "T4": (511, [4]),
    "T5": (511, [5]),
    "T6": (511, [6]),
    "T14": (511, [1, 4]),
    "DEFTYPE": (511, []),
}

# Fonts whose `prep` is this code: a threshold of 14 pixels to the em,
# asked for with the projection vector on x and on y; dropout control only
# for a stretched glyph, and only for one that isn't (SCANCTRL's bits 10
# and 13); on up to the size that GETINFO gives as the rasterizer's
# version; and none, with each glyph asking for SCANTYPE 0 itself.
CODE = {
    "ATX": "01 B8 01 0E 85",
    "ATY": "00 B8 01 0E 85",
    "WIDE": "00 B8 04 01 85",
    "NOTWIDE": "00 B8 21 20 85",
    "VERSION": "00 B0 01 88 B8 01 00 60 85",
    "GLYPHS": "00 B0 00 85",
}
ON = bytes.fromhex("B8 01 FF 85 B0 00 8D")
NO = bytes.fromhex("B0 00 85")

# Fonts whose `prep` turns dropout control on and then runs SCANCTRL once
# more, with one of its conditions for "off": above 1 pixel to the em
# (bit 11), unless rotated (12), unless stretched (13).
CODE |= {
    "OFF11": "B8 01 FF 85 B8 08 01 85",
    "OFF12": "B8 01 FF 85 B8 10 01 85",
    "OFF13": "B8 01 FF 85 B8 20 01 85",
}

# Fonts where only some glyphs ask: every second one turns dropout control
# on, or off, against `prep`; all turn it on, in a font whose `gasp` table
# leaves sizes up to 10 pixels to the em unhinted; and all turn it on, but
# every second glyph is a composite of the one before it, with no program
# in the first half of them and one that does nothing in the other.
SOME = {
    "MIXON": NO,
    "MIXOFF": ON,
    "GASP": NO,
    "PARTS": NO,
}


def shape(rng, pen, kind):
    """A thin shape of one of eight kinds, in units, 1024 to the em."""

    def at(lo=40, hi=680):
        return rng.randint(lo, hi)

    def path(points):
        area = sum(
            a[0] * b[1] - b[0] * a[1]
            for a, b in zip(points, points[1:] + points[:1])
        )
        if area > 0:  # An outer contour goes clockwise.
            points = points[::-1]
        pen.moveTo(points[0])
        for p in points[1:]:
            pen.lineTo(p)
        pen.closePath()

    def stroke(x0, y0, x1, y1, w):
        dx, dy = x1 - x0, y1 - y0
        n = max(1, (dx * dx + dy * dy) ** 0.5)
        ox, oy = round(-dy * w / n / 2), round(dx * w / n / 2)
        path([(x0 + ox, y0 + oy), (x1 + ox, y1 + oy),
              (x1 - ox, y1 - oy), (x0 - ox, y0 - oy)])

    w = rng.choice([4, 10, 20, 30, 40, 50, 60])
    if kind == 0:  # A stroke at any slant.
        stroke(at(), at(), at(), at(), w)
    elif kind == 1:  # An upright bar.
        x, y = at(), at()
        path([(x, y), (x + w, y), (x + w, y + at()), (x, y + at())])
    elif kind == 2:  # A level bar.
        x, y = at(), at()
        path([(x, y), (x + at(), y), (x + at(), y + w), (x, y + w)])
    elif kind == 3:  # Two strokes that meet, as an arm on a stem.
        x, y = at(), at()
        stroke(x, y, at(), at(), w)
        stroke(x, y, at(), at(), w)
    elif kind == 4:  # A wedge that ends in a point.
        path([(at(), at()), (at(), at()), (at(), at())])
    elif kind == 5:  # A thin ring.
        x, y, r = at(200, 500), at(200, 500), at(60, 200)
        for s, d in ((r, 1), (r - w // 2 - 2, -1)):
            k = [(x - s, y), (x - s, y + s), (x, y + s), (x + s, y + s),
                 (x + s, y), (x + s, y - s), (x, y - s), (x - s, y - s)]
            if d < 0:
                k = [k[0]] + k[:0:-1]
            pen.moveTo(k[0])
            for i in range(1, 8, 2):
                pen.qCurveTo(k[i], k[(i + 1) % 8])
            pen.closePath()
    elif kind == 6:  # A curved stroke.
        a, b, c = (at(), at()), (at(), at()), (at(), at())
        pen.moveTo(a)
        pen.qCurveTo(b, c)
        pen.lineTo((c[0] + w, c[1] + w // 2))
        pen.qCurveTo((b[0] + w, b[1] + w // 2), (a[0] + w, a[1] + w // 2))
        pen.closePath()
    else:  # Bars on whole and half pixels.
        x, y = 32 * at(1, 20), 32 * at(1, 20)
        path([(x, y), (x + 32, y), (x + 32, y + 32 * at(1, 12)),
              (x, y + 32 * at(1, 12))])
        stroke(32 * at(1, 20), 32 * at(1, 20), 32 * at(1, 20),
               32 * at(1, 20), w)


def make(name, code, out):
    fb = FontBuilder(1024, isTTF=True)
    names = [".notdef"] + [f"g{c:02X}" for c in CODES]
    fb.setupGlyphOrder(names)
    fb.setupCharacterMap({CP1252[c]: f"g{c:02X}" for c in CODES})
    rng = random.Random(98)
    glyphs = {}
    for i, n in enumerate(names):
        pen = TTGlyphPen(None)
        if i:
            shape(rng, pen, i % 8)
        if name == "PARTS" and i and i % 2 == 0:
            pen = TTGlyphPen(glyphs)
            pen.addComponent(names[i - 1], (1, 0, 0, 1, 64, 32))
            g = pen.glyph()
            if i > len(names) // 2:
                g.program = Program()
                g.program.fromBytecode(b"\0")
            glyphs[n] = g
            continue
        g = pen.glyph()
        if name in SOME and g.numberOfContours > 0:
            g.program = Program()
            turned = ON if name != "MIXOFF" else NO
            asks = i % 2 or not name.startswith("MIX")
            g.program.fromBytecode(turned if asks else b"\0")
        elif (i % 16 >= 8 or name == "GLYPHS") and g.numberOfContours > 0:
            g.program = Program()
            g.program.fromBytecode(ON if name == "GLYPHS" else b"\0")
        glyphs[n] = g
    fb.setupGlyf(glyphs)
    left = {n: getattr(glyphs[n], "xMin", 0) for n in names}
    fb.setupHorizontalMetrics({n: (768, left[n]) for n in names})
    fb.setupHorizontalHeader(ascent=820, descent=-204)
    face = f"Scan {name}"
    fb.setupNameTable({"familyName": face, "styleName": "Regular",
                       "uniqueFontIdentifier": face, "fullName": face,
                       "psName": f"Scan{name}", "version": "Version 1.0"})
    fb.setupOS2(sTypoAscender=820, sTypoDescender=-204, usWinAscent=820,
                usWinDescent=204, xAvgCharWidth=768,
                ulCodePageRange1=1, fsType=0)
    fb.setupPost()
    if code:
        prep = fb.font["prep"] = newTable("prep")
        prep.program = Program()
        prep.program.fromBytecode(code)
    if name == "GASP":
        gasp = fb.font["gasp"] = newTable("gasp")
        gasp.version = 0
        gasp.gaspRange = {10: 2, 0xFFFF: 3}
    fb.font["maxp"].maxSizeOfInstructions = 8
    fb.font["maxp"].maxStackElements = 16
    fb.font["head"].created = fb.font["head"].modified = 0
    fb.font.recalcTimestamp = False
    fb.save(out / f"{name}.TTF")
    return face


def main():
    repository, out = map(pathlib.Path, sys.argv[1:3])
    out.mkdir(parents=True, exist_ok=True)
    lines = []
    for name, (control, types) in FONTS.items():
        code = b""
        if control is not None:
            code = bytes([0xB8, *control.to_bytes(2, "big"), 0x85])
            code += bytes(b for t in types for b in (0xB0, t, 0x8D))
        face = make(name, code, out)
        lines.append(f"{name}.TTF|{face}|400|0|-16*,-13,-21,-16x20*,-13x6")
    for name, code in CODE.items():
        face = make(name, bytes.fromhex(code), out)
        sizes = "-12,-14,-15,-16,-12x20,-16x5,-20x9"
        if name == "VERSION":
            sizes = ",".join(f"-{n}" for n in range(31, 45))
        elif name.startswith("OFF"):
            sizes = "-16*,-16x20*,-13x6*"
        lines.append(f"{name}.TTF|{face}|400|0|{sizes}")
    for name, code in SOME.items():
        face = make(name, code, out)
        lines.append(f"{name}.TTF|{face}|400|0|-8*,-9*,-10*,-11*,-16*")
    each = (8, 11, 13, 16)
    small = ",".join(f"-{n}{'*' * (n in each)}"
                     for n in (*range(7, 25), 28, 32, 40))
    wide = "-10x6*,-10x9*,-13x12*,-16x5,-12x4,-20x14,-24x8*"
    folder = repository / "src/win32/gdi32/liberation"
    for family, short in (("Sans", "SANS"), ("Serif", "SERF"), ("Mono", "MONO")):
        for style, end, weight, italic in (
            ("Regular", "", 400, 0), ("Bold", "B", 700, 0),
            ("Italic", "I", 400, 1), ("BoldItalic", "Z", 700, 1),
        ):
            shutil.copyfile(folder / f"Liberation{family}-{style}.ttf",
                            out / f"{short}{end}.TTF")
            lines.append(f"{short}{end}.TTF|Liberation {family}|{weight}|"
                         f"{italic}|{small},{wide}")
        # A weight and a slant that the file doesn't have.
        for weight, italic in ((700, 0), (400, 1)):
            lines.append(f"{short}.TTF|Liberation {family}|{weight}|{italic}|"
                         "-8*,-11*,-13*,-16*,-24*")
    for face in ("Arial", "Times New Roman", "Courier New"):
        for weight in (400, 700):
            sizes = f"{small},{wide}".replace("*", "")
            lines.append(f"-|{face}|{weight}|0|{sizes}")
    (out / "LIST.TXT").write_bytes("".join(f"{s}\r\n" for s in lines).encode())


main()
