"""levels.py FOLDER: the levels of all three programs. FOLDER has one folder
for each program's run with the register log. Their names start with
"run", and each has reg.log and V3Z.TXT. Folders without a reg.log are
skipped. Each case is matched to its triangle by the marker colour. Prints
the level (zaColor's low 16 bits) and whether the logged W is NaN. Written
after the runs. Its exit code and the checks of fbzMode's bits are newer
still (README.md). Exits 1 if any check fails, and says which.
"""

import math
import os
import sys
from collections import Counter

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import records as R  # noqa: E402

folder = sys.argv[1]
bad, counts = [], []
for d in sorted(os.listdir(folder)):
    run = os.path.join(folder, d)
    if not d.startswith("run") or not os.path.isfile(os.path.join(run, "reg.log")):
        continue
    texts = [f for f in os.listdir(run) if f.upper().startswith("V3") and f.upper().endswith(".TXT")]
    print("==", d, texts)
    if [f.upper() for f in texts] != ["V3Z.TXT"]:
        bad.append(f"{d}: there isn't one V3Z.TXT")
        continue
    lines = [x for x in R.text_lines(run) if x.startswith("case ")]
    fields = R.FIELDS if not lines or " mode=" in lines[0] else R.P_FIELDS
    cases = [c for x in lines if (c := R.read_case(x, fields, bad))]
    counts.append(len(cases))
    found, total = R.read_log(run, bad)
    print("   cases", len(cases), "triangles", total)
    used = Counter(c["marker"] for c in cases)
    for m, n in used.items():
        if n != 1:
            bad.append(f"{d}: marker {m} is in {n} cases")
    seen, wrong = Counter(), []
    for c in cases:
        bias = int(c["bias"], 16)
        hits = found.get(c["marker"], [])
        if len(hits) != 1 or not hits[0]["S"]:
            bad.append(f"{d}: marker {c['marker']} doesn't have one triangle with its vertices in the log")
            continue
        t = hits[0]
        # The level is a 16-bit field.
        if int(t["za"], 16) & 0xFFFF != -2 * bias & 0xFFFF:
            wrong.append((c["n"], hex(bias), R.level(t)))
        if R.fbz_bit(t, 20) or not R.fbz_bit(t, 16) and (bias or R.level(t)):
            bad.append(f"{d}, case {c['n']}: the bias is off, or its source bit is on: fbzMode {t['fbz']}")
        nan = any(math.isnan(R.f32(w)) for v in t["S"] for w in v[1:])
        seen[c.get("mode", "?"), bias, R.level(t), "card by W" if R.fbz_bit(t, 3) else "card by Z",
             "NaN" if nan else "no NaN"] += 1
    print("   matched", sum(seen.values()), "not -2 x ZBIAS", wrong)
    if wrong:
        bad.append(f"{d}: levels that aren't -2 x ZBIAS: {wrong}")
    for (mode, bias, level, by, nan), n in sorted(seen.items()):
        print("  ", mode, "ZBIAS", hex(bias), "level %04X" % (level & 0xFFFF), by, nan, "draws", n)
wanted = sorted((len(R.FIRST), len(R.SECOND), 66))
if sorted(counts) != wanted:
    bad.append(f"the runs have {counts} cases, and one each of {wanted} is expected")
R.finish(bad)
