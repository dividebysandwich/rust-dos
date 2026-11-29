"""analyse.py RUN: V3Z.TXT's cases against reg.log's triangles, as RULES.md
says. Written before any run. It prints every case's registers, what
differs from bias 0's, and the controls. It doesn't name an outcome.
Exits 1 if a marker is missing or repeated, a call failed, or orders A
and B differ.
"""
import re
import struct
import sys

run = sys.argv[1]
bad = 0
cases = []
for line in open(run + "/V3Z.TXT", encoding="latin-1"):
    line = line.strip()
    if line.startswith("case "):
        c = dict(re.findall(r"(\w+)=(\S+)", line))
        c["n"] = int(line.split()[1])
        cases.append(c)
    else:
        print(line)


def f(h):
    return struct.unpack(">f", bytes.fromhex(h))[0]


found, setup, last, total = {}, None, "", 0
for line in open(run + "/reg.log"):
    if line.startswith("S "):
        setup = line.strip()
        continue
    total += 1
    t = dict(re.findall(r"(\w+)=(\S+)", line))
    t["S"], setup = setup, None
    rgb = [int(x) >> 12 for x in t["rgb"].split(",")]
    if all(0 <= x < 256 for x in rgb):
        found.setdefault("%02X%02X%02X" % tuple(rgb), []).append(t)
print(f"== {len(cases)} cases, {total} triangles in the log")

KEYS = ("fbz", "za", "z", "w")
OTHER = ("path", "alpha", "fog", "setup", "drgb")
base, seen = {}, {}
rows = []
for c in cases:
    group = (c["mode"], c["order"], c["set"], c["depth"])
    if any(int(c[k], 16) & 0x80000000 for k in ("set_hr", "get_hr", "draw_hr")):
        print("CALL FAILED, no result:", c)
        bad = 1
        continue
    hits = found.get(c["marker"], [])
    if len(hits) != 1:
        print(f"MARKER {c['marker']} of case {c['n']}: {len(hits)} triangles")
        bad = 1
        continue
    t = hits[0]
    v = {k: t[k] for k in KEYS}
    v["vertices"] = ()
    if t["S"]:
        v["vertices"] = tuple(re.findall(r" z=(\S+) wb=(\S+)", t["S"]))
    rows.append((group, c, t, v))
    if int(c["bias"], 16) == 0:
        base.setdefault(group, v)

for group, c, t, v in rows:
    b = base.get(group)
    fbz, za = int(t["fbz"], 16), int(t["za"], 16)
    level = (za & 0xFFFF) - (0x10000 if za & 0x8000 else 0)
    diff = "no bias 0 to compare with" if b is None else \
        ",".join(k for k in v if v[k] != b[k]) or "same as bias 0"
    print(f"{' '.join(group)} bias={int(c['bias'], 16):X} read={int(c['read'], 16):X} "
          f"fbz={fbz:08X} (W={fbz >> 3 & 1} depth={fbz >> 4 & 1} func={fbz >> 5 & 7} "
          f"write={fbz >> 10 & 1} BIAS={fbz >> 16 & 1} source={fbz >> 20 & 1} "
          f"float_z={fbz >> 21 & 1}) level={level} za={za:08X} z={t['z']} w={t['w']} "
          f"vertices={[(f(z), f(w)) for z, w in v['vertices']]} [{diff}]")

print("== CONTROL 2, orders A and B")
for group, c, t, v in rows:
    if group[1] == "outside":
        continue
    key = (group[0], group[2], group[3], c["bias"])
    if key in seen and seen[key] != v:
        print("DIFFERENT:", key, seen[key], v)
        bad = 1
    seen.setdefault(key, v)
print(len(seen), "pairs compared")

print("== other registers, every value with its groups")
for k in OTHER:
    values = {}
    for group, c, t, v in rows:
        values.setdefault(t[k], set()).add((group[0], group[2]))
    for value, groups in values.items():
        print(k, value, sorted(groups))
sys.exit(bad)
