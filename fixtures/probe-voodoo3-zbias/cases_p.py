"""The third program's cases, matrices and vertices (PLAN-P.md), as f32
bits. This is the only list of them, and v3p_table.h is made from it.

cases_p.py HEADER: write the C header.
"""
import struct
import sys


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def bits(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


def unbits(b):
    return struct.unpack("<f", struct.pack("<I", b))[0]


# Near and far planes. P1 is the first W probe's.
PLANES = {"P1": (1.0, 100.0), "P2": (1.0, 8192.0), "P3": (2.0, 1000.0), "P4": (3.0, 100.0)}


def matrix(name):
    """(_33, _43), each an f32. _11 = _22 = _34 = 1 and the rest is 0."""
    n, f = PLANES[name]
    q = f / (f - n)
    return f32(q), f32(-n * q)


W = (4.0, 5.0, 6.0)


def fitted(name):
    n, f = PLANES[name]
    q = f / (f - n)
    return [(f32(q * (1.0 - n / w)), f32(1.0 / w)) for w in W]


X = fitted("P1")
VERTICES = {"X": X, "Y": [(f32(z + 0.125), r) for z, r in X], "R": [(z, f32(r * 0.75)) for z, r in X]}
for _p in ("P2", "P3", "P4"):
    VERTICES["fit" + _p] = fitted(_p)

# The projection that's set before each block's BeginScene.
BEGIN = {0: None, 1: "P1", 2: "P2", 3: "P3", 4: "P4", 5: "P2", 6: "P3", 7: "P1", 8: "P1"}
FOG = ("off", "vertex", "table")

# (block, name, vertices, projections set just before the draw inside the
# scene, fog, depth mode). "near" and "far" are the first W probe's
# vertices, which the probe works out with that probe's own code. "xyz"
# has x, y and z = w instead of z and rhw.
CASES = []
for _v in "XYR":
    CASES.append((0, _v, _v, (), "off", "W"))
for _v in ("near", "far", "X", "Y", "R"):
    CASES.append((1, _v, _v, (), "off", "W"))
for _b, _p in ((2, "P2"), (3, "P3"), (4, "P4")):
    for _v in "XYR":
        CASES.append((_b, _v, _v, (), "off", "W"))
    CASES.append((_b, "fit", "fit" + _p, (), "off", "W"))
for _i, _s in enumerate((("P3",), ("P4",), ("P3",), ("P4", "P3"))):
    CASES.append((5, f"change{_i + 1}", "X", _s, "off", "W"))
CASES.append((6, "xyzP3", "xyz", (), "off", "W"))
CASES.append((6, "xyzP4", "xyz", ("P4",), "off", "W"))
for _m in "WZ":
    for _f in FOG:
        CASES.append((7, f"fog-{_f}-{_m}", "X", (), _f, _m))
CASES.append((8, "X", "X", (), "off", "W"))
assert len(CASES) == 33

BIASES = (0, 2)
COLUMNS, CELL = 18, 32


def place(n):
    """Triangle n's corner. Its other two corners are 20 pixels to the
    right and 20 down. The depth is read 4 pixels in from each side."""
    return 16 + (n % COLUMNS) * CELL, 16 + (n // COLUMNS) * CELL


def triangles():
    """Every triangle in order: (number, case, bias, projections), where
    projections is {"L": last set, "S": at BeginScene, "F": first}."""
    out, last, first, block = [], None, None, None
    for case in CASES:
        if case[0] != block:
            block = case[0]
            last = BEGIN[block] or last
            first = first or last
            begin = last
        for p in case[3]:
            last = p
            first = first or p
        for bias in BIASES:
            out.append((len(out), case, bias, {"L": last, "S": begin, "F": first}))
    return out


def header():
    names = list(PLANES)
    tables = list(VERTICES)
    lines = ["/* Made by cases_p.py. Don't edit it. */"]
    lines.append("static const char *const projection_names[] = {%s};" % ", ".join(f'"{n}"' for n in names))
    lines.append("/* _33 and _43 */")
    lines.append("static const DWORD projections[][2] = {%s};" % ", ".join(
        "{0x%08Xu, 0x%08Xu}" % tuple(bits(v) for v in matrix(n)) for n in names))
    lines.append("/* z and rhw of each vertex: %s */" % ", ".join(tables))
    lines.append("static const DWORD vertices[][3][2] = {")
    for t in tables:
        lines.append("    {%s}," % ", ".join("{0x%08Xu, 0x%08Xu}" % (bits(z), bits(r)) for z, r in VERTICES[t]))
    lines.append("};")
    lines.append("/* The projection set before each block's BeginScene, -1: none. */")
    lines.append("static const int begin[] = {%s};" % ", ".join(
        str(names.index(BEGIN[b]) if BEGIN[b] else -1) for b in sorted(BEGIN)))
    lines.append("enum { NEAR_W = -1, FAR_W = -2, XYZ = -3 };")
    lines.append("/* block, name, vertices, two projections set first (-1: none), fog (0 off,")
    lines.append(" * 1 vertex, 2 table), by W */")
    lines.append("static const struct {\n    int block;\n    const char *name;\n    int vertices, set[2], fog, by_w;\n} cases[] = {")
    special = {"near": "NEAR_W", "far": "FAR_W", "xyz": "XYZ"}
    for block, name, v, sets, fog, mode in CASES:
        s = [names.index(p) for p in sets] + [-1] * (2 - len(sets))
        lines.append('    {%d, "%s", %s, {%d, %d}, %d, %d},' % (
            block, name, special.get(v) or tables.index(v), s[0], s[1], FOG.index(fog), mode == "W"))
    lines.append("};")
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    with open(sys.argv[1], "x", encoding="ascii", newline="\n") as f_out:
        f_out.write(header())
    print("written:", sys.argv[1])
