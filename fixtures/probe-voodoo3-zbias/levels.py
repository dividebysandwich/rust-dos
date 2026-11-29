# python -I levels.py FOLDER: FOLDER has one folder for each run, whose
# name starts with "run", with reg.log and the program's V3Z.TXT.
# Each logged triangle of the three programs is matched to its case by
# the marker colour. Prints the level (zaColor's low 16 bits) and whether
# the logged W is NaN. Written after the runs.
import os
import re
import struct
import sys
from collections import Counter

V = sys.argv[1]


def num(x):
    return struct.unpack("<f", struct.pack("<I", int(x, 16)))[0]


for d in sorted(os.listdir(V)):
    p = os.path.join(V, d)
    reg = os.path.join(p, "reg.log")
    if not d.startswith("run") or not os.path.isfile(reg):
        continue
    txt = [f for f in os.listdir(p) if re.fullmatch(r"V3\w*\.TXT", f, re.I)]
    print("==", d, txt)
    if len(txt) != 1:
        continue
    cases = {}
    for line in open(os.path.join(p, txt[0]), encoding="latin-1"):
        m = re.search(r"marker=([0-9A-Fa-f]{6})", line)
        if m and "bias=" in line:
            key = int(m.group(1), 16)
            if key in cases:
                print("   a marker used twice:", m.group(1))
            mode = re.search(r"mode=(\w+)", line)
            bias = re.search(r"bias=([0-9A-Fa-f]{8})", line)
            cases[key] = (mode.group(1) if mode else "?", int(bias.group(1), 16))
    text = open(reg, encoding="latin-1").read().split("\n")
    print("   cases", len(cases), "S", sum(x.startswith("S ") for x in text),
          "T", sum(x.startswith("T ") for x in text),
          "ffc00000 any case", sum("ffc00000" in x.lower() for x in text))
    seen, wrong, unmatched = Counter(), [], 0
    last = None
    for line in text:
        if line.startswith("S "):
            last = line
        elif line.startswith("T ") and last is not None:
            c = re.search(r"rgba=(\d+),(\d+),(\d+)", last)
            key = int(c.group(1)) << 16 | int(c.group(2)) << 8 | int(c.group(3)) if c else None
            za = int(re.search(r"\bza=([0-9A-Fa-f]+)", line).group(1), 16) & 0xFFFF
            fbz = int(re.search(r"\bfbz=([0-9A-Fa-f]+)", line).group(1), 16)
            ws = tuple(sorted(set(re.findall(r"\b(wb|w0)=([0-9A-Fa-f]{8})", last))))
            nan = any(num(x) != num(x) for _, x in ws)
            last = None
            if key not in cases:
                unmatched += 1
                continue
            mode, bias = cases[key]
            if za != (-2 * bias) & 0xFFFF:
                wrong.append((mode, hex(bias), hex(za)))
            seen[(mode, bias, za, "card by W" if fbz >> 3 & 1 else "card by Z",
                  "NaN" if nan else "no NaN")] += 1
    print("   matched", sum(seen.values()), "unmatched", unmatched, "not -2 x ZBIAS", wrong)
    for k in sorted(seen):
        print("  ", k[0], "ZBIAS", hex(k[1]), "level %04X" % k[2], k[3], k[4], "draws", seen[k])
    for line in text:
        if line.startswith("S ") and "ffc00000" in line.lower():
            print("   a NaN line:", line[:150])
            break
