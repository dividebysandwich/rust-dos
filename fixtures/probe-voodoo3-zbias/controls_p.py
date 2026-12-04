"""controls_p.py RUN FIRST SECOND: PLAN-P.md's controls 2 to 4 and its rules
for the level, for v3p.c's RUN. FIRST and SECOND are the runs of v3z.c and
v3w.c with their logs. control1.py has control 1. Written after the runs,
from PLAN-P.md's text. Exits 1 if any check fails, and says which.
"""

import math
import os
import re
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cases_p as P  # noqa: E402
import records as R  # noqa: E402


def matrix_bits(name):
    """What the program prints for this projection."""
    words = [0] * 16
    words[0] = words[5] = words[11] = P.bits(1.0)
    words[10], words[14] = (P.bits(x) for x in P.matrix(name))
    return ",".join("%08X" % x for x in words)


def projections():
    """The projections in the order the program sets them."""
    out, block = [], None
    for case in P.CASES:
        if case[0] != block:
            block = case[0]
            if P.BEGIN[block]:
                out.append(P.BEGIN[block])
        out.extend(case[3])
    return out


def vertex_order(n, t):
    """Which of the case's corners each logged vertex is, from their
    places in 1/16 pixels, or None if one isn't at a corner."""
    left, top = P.place(n)
    corners = [(left, top), (left + 20, top), (left, top + 20)]
    order = []
    for k in "abc":
        x, y = (int(v) / 16 for v in t[k].split(","))
        order += [i for i, (cx, cy) in enumerate(corners) if abs(x - cx) <= 1 and abs(y - cy) <= 1]
    return order if sorted(order) == [0, 1, 2] else None


def one_line(lines, start):
    """The only line that starts so, or None."""
    found = [x for x in lines if x.startswith(start)]
    return found[0] if len(found) == 1 else None


run, first, second = sys.argv[1:]
triangles = P.triangles()
expected = [{"block": str(case[0]), "name": case[1], "bias": "%08X" % bias} for _, case, bias, _ in triangles]
lines, pairs, bad = R.read_run(run, R.P_FIELDS, expected)
rows = {}
for c, t in pairs:
    if c["n"] < len(triangles):
        rows[c["n"]] = (triangles[c["n"]][1], triangles[c["n"]][2], c, t)

print("== CONTROL 2, block 1's near and far triangles against the second program's")
old = {}
for c, t in R.read_run(second, R.FIELDS, R.SECOND)[1]:
    if (c["mode"], c["set"], c["order"]) == ("W", "opaque", "A"):
        old[c["depth"], int(c["bias"], 16)] = (c["n"], t)
for n, (case, bias, c, t) in rows.items():
    if case[0] != 1 or case[1] not in ("near", "far"):
        continue
    name = f"control 2, {case[1]} with ZBIAS {bias}"
    if (case[1], bias) not in old:
        bad.append(f"{name}: no triangle of the second program")
        continue
    old_n, o = old[case[1], bias]
    if [v[:2] for v in t["S"]] != [v[:2] for v in o["S"]]:
        bad.append(f"{name}: other z or W bits")
    order = vertex_order(n, t)
    if order is None or order != vertex_order(old_n, o):
        bad.append(f"{name}: the vertices are in another order")
    if R.level(t) != -2 * bias:
        bad.append(f"{name}: the level is {R.level(t)}")
    if t["fbz"] != "00010E79":
        bad.append(f"{name}: fbzMode is {t['fbz']}")
    print(case[1], "ZBIAS", bias, "z and W bits", [v[:2] for v in t["S"]], "order", order)

print("== CONTROL 3, what reads back")
wanted = [(name, "1", matrix_bits(name)) for name in projections()]
found = []
for line in lines:
    if line.startswith("projection "):
        m = re.fullmatch(rf"projection (\w+) set_hr=({R.HEX}) get_hr=({R.HEX}) same=(\d) bits=(\S+)", line)
        found.append((m[1], m[4], m[5]) if m else line)
        if m and (R.failed(m[2]) or R.failed(m[3])):
            bad.append(f"control 3: a projection's call failed: {line[:60]}")
if found != wanted:
    bad.append("control 3: the projections aren't the expected ones, read back as they were set")
print(len(found), "projections,", len(wanted), "expected")
for n, (case, bias, c, t) in rows.items():
    if c["read"] != c["bias"]:
        bad.append(f"control 3, case {n}: ZBIAS reads back as {c['read']}")

print("== CONTROL 4, the driver and the device")
first_lines = R.text_lines(first)
for start in ("driver=", "the device's GUID: ", "Windows "):
    a, b = one_line(lines, start), one_line(first_lines, start)
    print(a)
    if a is None or a != b:
        bad.append(f"control 4: the {start!r} line isn't the first program's")
caps = one_line(lines, "line raster=")
print(caps)
if caps is None or " ZBIAS=1 WBUFFER=1 " not in caps:
    bad.append("control 4: the device doesn't report both ZBIAS and WBUFFER")
formats = [x for x in lines if x.startswith("depth format: ")]
print(formats)
if len(formats) != 1 or " bits=16 " not in formats[0]:
    bad.append("control 4: there isn't one depth format, with 16 bits")

print("== the level of each case, and what else changes with ZBIAS")
not_finite = 0
for n, (case, bias, c, t) in rows.items():
    name = f"case {n}, block {case[0]} {case[1]} with ZBIAS {bias}"
    if R.level(t) != -2 * bias:
        bad.append(f"{name}: the level is {R.level(t)}")
    if not R.fbz_bit(t, 16) or R.fbz_bit(t, 20):
        bad.append(f"{name}: the bias is off, or its source bit is on: fbzMode {t['fbz']}")
    if R.fbz_bit(t, 3) != (case[5] == "W"):
        bad.append(f"{name}: fbzMode bit 3 doesn't match the mode")
    if bias != P.BIASES[0] or n + 1 not in rows:
        continue
    other = rows[n + 1][3]
    changed = [k for k in ("fbz", "path", "alpha", "fog", "setup", "drgb") if t[k] != other[k]]
    if t["za"][:4] != other["za"][:4]:
        changed.append("zaColor's high half")
    if t["S"] != other["S"]:
        changed.append("vertices")
    places = [k for k in "zw" if t[k] != other[k]]
    finite = all(math.isfinite(R.f32(v[1])) for x in (t, other) for v in x["S"])
    not_finite += not finite
    counts = case[5] == "Z" or finite
    print(f"block {case[0]} {case[1]} by {case[5]}: changes {changed + places or 'nothing'}"
          f"{'' if finite else ', W is not finite'}")
    if counts and (changed or places and case[0] != 6):
        bad.append(f"{name}: these change with ZBIAS: {changed + (places if case[0] != 6 else [])}")
print(not_finite, "pairs where W isn't finite (their levels count too, and are reported apart)")

print("== block 8 against block 1 (a note: it isn't about the levels)")
by_name = {(case[0], case[1], bias): t for case, bias, _, t in rows.values()}
for bias in P.BIASES:
    a, b = by_name.get((1, "X", bias)), by_name.get((8, "X", bias))
    if a and b:
        print("ZBIAS", bias, "differs in", [k for k in ("S", "fbz", "za", "fog") if a[k] != b[k]] or "nothing")

print("== block 7's fog (a note), against fog off with the same depth mode")
for mode in "WZ":
    base = by_name.get((7, f"fog-off-{mode}", 0))
    for fog in P.FOG[1:]:
        t = by_name.get((7, f"fog-{fog}-{mode}", 0))
        if base and t:
            print(f"by {mode}, {fog} fog differs in",
                  [k for k in ("S", "z", "w", "fog", "path", "setup", "fbz", "alpha") if t[k] != base[k]] or "nothing")
R.finish(bad)
