#!/usr/bin/env python3
"""python -I rows.py: prints each row's expected result.
python -I rows.py header: prints rows.h, which offset.c includes.

The rows of a check of OpenGL's polygon offset, drawn with a ToadForce's
OpenGL renderer. The expected values come from OpenGL 1.3, section 3.5.5,
and from main's formula (0a645d16, src/win32/opengl32/draw.rs 539-543 and
src/win32/ddraw/d3d/hal/toadforce.rs 997). None comes from a run.

Each row is drawn twice, in two cells. Cell A is checked against 3.5.5,
and cell B against main's formula. A cell is red where the depth is in
its range, blue where it's nearer, and yellow where it's farther or
nothing was drawn.
"""
import math
import sys
from fractions import Fraction

ROOM = 2  # Steps around each expected depth, for the host's rounding.
DEEPEST = 65535
QUAD, LINES = "GL_QUADS", "GL_LINES"
FILL, LINE, POINT = 1, 2, 4  # The switches.
MIDDLE = Fraction(131069, 4)  # 32767.25: a quarter step off a step.

# (what, kind, polygon mode, switches on, factor, units,
#  (depth at the cell's corner, its change a pixel along x, and along y),
#  the pixel looked at)
ROWS = [
    ("units above 0", QUAD, "GL_FILL", FILL, 0, 40, (MIDDLE, 0, 0), (8, 11)),
    ("units below 0", QUAD, "GL_FILL", FILL, 0, -40, (MIDDLE, 0, 0), (8, 11)),
    ("slope along x, both above 0", QUAD, "GL_FILL", FILL, 4, 60, (MIDDLE, 10, 0), (8, 11)),
    ("slope along y, both below 0", QUAD, "GL_FILL", FILL, -4, -60, (MIDDLE, 0, 10), (8, 11)),
    ("diagonal slope", QUAD, "GL_FILL", FILL, 10, 0, (MIDDLE, 6, 8), (8, 11)),
    ("units past 16 bits, above 0", QUAD, "GL_FILL", FILL, 0, 40000,
     (Fraction(40001, 4), 0, 0), (8, 11)),
    ("units past 16 bits, below 0", QUAD, "GL_FILL", FILL, 0, -40000,
     (Fraction(200001, 4), 0, 0), (8, 11)),
    ("lines of a polygon, only FILL on", QUAD, "GL_LINE", FILL, 0, 40, (MIDDLE, 0, 0), (8, 8)),
    ("lines of a polygon, only LINE on", QUAD, "GL_LINE", LINE, 0, 40, (MIDDLE, 0, 0), (8, 8)),
    ("points of a polygon, only POINT on", QUAD, "GL_POINT", POINT, 0, 40,
     (MIDDLE, 0, 0), (1, 8)),
    ("GL_LINES, all three on", LINES, "GL_FILL", FILL | LINE | POINT, 0, 40,
     (MIDDLE, 0, 0), (8, 8)),
    ("control: every switch off", QUAD, "GL_FILL", 0, 4, 40, (MIDDLE, 0, 0), (8, 11)),
]


def plain(row):
    """The depth at the pixel without an offset: a step and a quarter."""
    (at, along, up), (x, y) = row[6], row[7]
    depth = at + along * (x + Fraction(1, 2)) + up * (y + Fraction(1, 2))
    assert depth - math.floor(depth) == Fraction(1, 4), row[0]
    return math.floor(depth)


def by_the_specification(row):
    """3.5.5: the least and the most the depth moves, in steps."""
    _, kind, mode, on, factor, units, (_, along, up), _ = row
    switch = {"GL_FILL": FILL, "GL_LINE": LINE, "GL_POINT": POINT}[mode]
    if kind == LINES or not on & switch:
        return 0, 0
    # m is formula 3.5, or 3.6 in its place. One m holds for the whole
    # quad, whose two triangles are in one plane. A step is r.
    exact = math.isqrt(along**2 + up**2)
    assert exact**2 == along**2 + up**2, row[0]
    moves = [m * factor + units for m in (exact, max(abs(along), abs(up)))]
    return min(moves), max(moves)


def by_main(row):
    """Main: how far its formula moves the depth, in steps."""
    on, factor, units = row[3:6]
    if not on & FILL:
        return 0
    bias = max(-32768, min(32767, factor + units))
    return -max(0, min(16, bias))  # ZBIAS is taken from the depth.


def colour(depths, window):
    """What a cell shows where the depth is in `depths`. The answer has
    to be the same with the host's rounding."""
    (low, high), (least, most) = depths, window
    if least + ROOM <= low and high <= most - ROOM:
        return "red"
    if high + ROOM < least:
        return "blue"
    if low - ROOM > most:
        return "yellow"
    raise AssertionError(f"{depths} in {window} isn't clear")


def expected():
    """For each row: the windows of its cells A and B, the depths on main
    and on the branch, and the two cells' colours on each."""
    found = []
    for row in ROWS:
        start = plain(row)
        spec = tuple(start + move for move in by_the_specification(row))
        main = (start + by_main(row),) * 2
        for depth in spec + main:
            assert ROOM < depth < DEEPEST - ROOM, row[0]
        windows = [(spec[0] - ROOM, spec[1] + ROOM), (main[0] - ROOM, main[1] + ROOM)]
        if spec == main:
            # The control. Both builds have to fail its cell B, which
            # shows that the check finds a depth that isn't right.
            assert row[3] == 0, row[0]
            windows[1] = (start + 8 - ROOM, start + 8 + ROOM)
        colours = {
            "main": [colour(main, w) for w in windows],
            "branch": [colour(spec, w) for w in windows],
        }
        found.append((windows, {"main": main, "branch": spec}, colours))
    return found


def header():
    print("/* Made by rows.py: don't edit. */")
    print("static const ROW rows[] = {")
    for row, (windows, _, _) in zip(ROWS, expected()):
        what, kind, mode, on, factor, units, (at, along, up), (x, y) = row
        numbers = ", ".join(f"{low}, {high}" for low, high in windows)
        print(f"    /* {what} */")
        print(f"    {{{kind}, {mode}, {on}, {factor}, {units}, {float(at)}, {along}, {up},")
        print(f"     {x}, {y}, {{{numbers}}}}},")
    print("};")


def table():
    print(f"Depths are in steps of 1/{DEEPEST}, with {ROOM} steps of room on each side.")
    for number, (row, (windows, depths, colours)) in enumerate(zip(ROWS, expected()), 1):
        print(f"{number}. {row[0]}: factor {row[4]}, units {row[5]}, {row[1]}, {row[2]}")
        print(f"   without an offset {plain(row)}; cell A {windows[0]}, cell B {windows[1]}")
        for build in ("main", "branch"):
            low, high = depths[build]
            depth = str(low) if low == high else f"{low} to {high}"
            print(f"   {build}: depth {depth}; A {colours[build][0]}, B {colours[build][1]}")


if __name__ == "__main__":
    assert len(ROWS) <= 12
    sys.stdout.reconfigure(newline="\n")
    if sys.argv[1:] == ["header"]:
        header()
    elif not sys.argv[1:]:
        table()
    else:
        sys.exit(2)
