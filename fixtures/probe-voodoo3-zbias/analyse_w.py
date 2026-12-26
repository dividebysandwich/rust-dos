"""analyse_w.py RUN: RULES-W.md's checks for v3w.c's run, with analyse.py's
that still hold, except control 1 (control1.py has that one). The first
version was written before any run. The check of the projection, and
analyse.py's new ones, were added after the results (README.md). Exits 1
if any check fails, and says which.
"""

import math
import os
import re
import struct
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import records as R  # noqa: E402
from analyse import analyse, bases, group_of  # noqa: E402

lines, rows, failed = analyse(sys.argv[1], R.SECOND)

print("== the projection")
q = 100.0 / 99.0
matrix = [0.0] * 16
matrix[0] = matrix[5] = matrix[11] = 1.0
matrix[10], matrix[14] = q, -q
found = [x for x in lines if x.startswith("projection read back:")]
m = re.fullmatch(r"projection read back:((?: \S+){16}) same", found[0]) if len(found) == 1 else None
try:
    # The program prints nine digits, which is enough for every f32.
    got = [struct.pack("<f", float(x)) for x in m[1].split()] if m else []
except (ValueError, OverflowError):
    got = []
if got != [struct.pack("<f", x) for x in matrix]:
    failed.append("the projection isn't RULES-W.md's, read back as it was set")
for call in ("SetTransform, projection", "GetTransform, projection"):
    if sum(x.startswith(call + ": ") for x in lines) != 1:
        failed.append(f"{call} isn't there once")

print("== CHECK W, at bias 0")
by_depth = {}
for c, t in rows:
    mode, order, states, depth = group_of(c)
    if mode != "W" or int(c["bias"], 16) != 0:
        continue
    name = f"W {order} {states} {depth}"
    w = [R.f32(v[1]) for v in t["S"]]
    rhw = [1 / ((4 + i) * (5.0 if depth == "far" else 0.5)) for i in range(3)]
    print(name, "wb", w, "wb / rhw", [a / b for a, b in zip(w, rhw)], "w", t["w"])
    if not all(math.isfinite(a) and a > 0 for a in w) or len(set(w)) != 3:
        failed.append(f"{name}: the vertices' w isn't finite, positive and different")
    if any(int(x) == -(1 << 63) for x in t["w"].split(",")):
        failed.append(f"{name}: startW or a gradient is a failed conversion's value")
    by_depth.setdefault(depth, set()).add(tuple(w))
if set(by_depth) != {"near", "far"} or by_depth["near"] & by_depth["far"]:
    failed.append("near and far don't have different w")

print("== levels and what changes with the bias")
base = bases(rows)
for c, t in rows:
    group, bias = group_of(c), int(c["bias"], 16)
    if group not in base:
        failed.append(f"{group}: no bias 0 to compare with")
        continue
    t0 = base[group]
    # Everything but zaColor, the place and the marker's colour.
    other = [k for k in ("fbz", "z", "w", "path", "alpha", "fog", "setup", "drgb") if t[k] != t0[k]]
    if [v[:2] for v in t["S"]] != [v[:2] for v in t0["S"]]:
        other.append("vertices")
    if t["za"][:4] != t0["za"][:4]:
        other.append("zaColor's high half")
    level, on, source = R.level(t), R.fbz_bit(t, 16), R.fbz_bit(t, 20)
    good = level == -2 * bias and on and not source and not other
    print(*group, f"bias={bias} level={level} bit16={on} bit20={source} "
          f"changed besides the level: {other or 'nothing'}", "" if good else "NOT -2 * ZBIAS ALONE")
    if not good:
        failed.append(f"{group} bias {bias}: it isn't -2 * ZBIAS alone")
    if group[0] == "Z" and t["fbz"] != "00010E71":
        failed.append(f"Z's fbzMode is {t['fbz']}, not 00010E71")
R.finish(failed)
