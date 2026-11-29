"""analyse_w.py RUN: analyse.py's checks, then RULES-W.md's. Written
before any run. Exits 1 if any check fails, and says which.
"""
import math
import os
import struct
import sys

here = os.path.dirname(os.path.abspath(__file__))
path = os.path.join(here, "analyse.py")
ns = {"__name__": "analyse", "__file__": path}
code = None
try:
    with open(path, encoding="utf-8") as f:
        exec(compile(f.read(), path, "exec"), ns)
except SystemExit as e:
    code = e.code
rows = ns["rows"]
failed = []
if code != 0:
    failed.append(f"analyse.py's exit code is {code}")
if len(rows) != 50 or len(ns["cases"]) != 50:
    failed.append(f"{len(ns['cases'])} cases and {len(rows)} rows, not 50 and 50")


def f32(h):
    return struct.unpack(">f", bytes.fromhex(h))[0]


print("== CHECK W, at bias 0")
by_depth = {}
for (mode, order, states, depth), c, t, v in rows:
    if mode != "W" or int(c["bias"], 16) != 0:
        continue
    name = f"W {order} {states} {depth}"
    if len(v["vertices"]) != 3:
        failed.append(f"{name}: {len(v['vertices'])} vertices in the log")
        continue
    w = [f32(b) for _, b in v["vertices"]]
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
base = {}
for group, c, t, v in rows:
    if int(c["bias"], 16) == 0:
        base.setdefault(group, (t, v))
for group, c, t, v in rows:
    bias = int(c["bias"], 16)
    fbz, za = int(t["fbz"], 16), int(t["za"], 16)
    level = (za & 0xFFFF) - (0x10000 if za & 0x8000 else 0)
    t0, v0 = base[group]
    # Everything but zaColor, the place and the marker's colour.
    other = [k for k in ("fbz", "z", "w", "path", "alpha", "fog", "setup", "drgb") if t[k] != t0[k]]
    if v["vertices"] != v0["vertices"]:
        other.append("vertices")
    if za >> 16 != int(t0["za"], 16) >> 16:
        other.append("zaColor's high half")
    good = level == -2 * bias and fbz >> 16 & 1 and not fbz >> 20 & 1 and not other
    print(*group, f"bias={bias} level={level} bit16={fbz >> 16 & 1} bit20={fbz >> 20 & 1} "
          f"changed besides the level: {other or 'nothing'}", "" if good else "NOT -2 * ZBIAS ALONE")
    if not good:
        failed.append(f"{group} bias {bias}")
    if group[0] == "Z" and fbz != 0x00010E71:
        failed.append(f"Z's fbzMode is {fbz:08X}, not 00010E71")
    if bool(fbz >> 3 & 1) != (group[0] == "W"):
        failed.append(f"{group}: fbzMode bit 3 doesn't match the mode")
print("== RESULT:", failed or "every check passes")
sys.exit(1 if failed else 0)
