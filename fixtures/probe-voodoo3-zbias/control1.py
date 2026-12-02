"""control1.py PROGRAM STOPS_A RUN_A STOPS_B RUN_B: control 1 for PROGRAM's
two runs, with the register log and without it. PROGRAM is 1 for v3z.c, 2
for v3w.c and 3 for v3p.c. RUN has the run's V3Z.TXT. STOPS is a text
file with a line of JSON for each stop:

    {"ms": 60000, "icount": 1, "emulated_ns": 2, "triangles": 3, "png": "hash"}

"png" is the screenshot's hash. Lines without "ms" are skipped. The lines
don't say which run had the log, so this doesn't check that. Written after
the runs (README.md). Exits 1 if the check fails, and says why.
"""

import json
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import records as R  # noqa: E402

STOPS = [60000, 66000, 68000, 70000, 73000, 76000, 80000, 90000, 100000, 120000]
# RULES.md names the first two, and PLAN-P.md all four.
EQUAL = ("icount", "png")
EQUAL_P = ("emulated_ns", "triangles")


def read_stops(path, bad):
    stops = []
    for line in R.read_text(path).split("\n"):
        try:
            stop = json.loads(line)
        except ValueError:
            continue
        if isinstance(stop, dict) and "ms" in stop:
            stops.append(stop)
    if [s["ms"] for s in stops] != STOPS:
        bad.append(f"{path}: the stops aren't the ten expected ones, in order")
    for s in stops:
        missing = [k for k in EQUAL + EQUAL_P if s.get(k) is None]
        if missing:
            bad.append(f"{path}: no {missing} at {s['ms']}")
    return stops


def read_bytes(run, bad):
    try:
        with open(os.path.join(run, "V3Z.TXT"), "rb") as f:
            data = f.read()
    except OSError as e:
        sys.exit(f"can't read a file: {e}")
    if data.split()[-1:] != [b"end"]:
        bad.append(f"{run}: V3Z.TXT doesn't end with end")
    return data


def main():
    program, stops_a, run_a, stops_b, run_b = sys.argv[1:]
    if program not in ("1", "2", "3"):
        sys.exit("PROGRAM is 1, 2 or 3")
    bad = []
    a, b = read_stops(stops_a, bad), read_stops(stops_b, bad)
    text_a, text_b = read_bytes(run_a, bad), read_bytes(run_b, bad)
    notes = []
    for x, y in zip(a, b):
        for k in EQUAL + EQUAL_P:
            if x.get(k) != y.get(k):
                where = bad if program == "3" or k in EQUAL else notes
                where.append(f"{k} differs at {x['ms']}")
    if text_a != text_b:
        (bad if program == "3" else notes).append("the two V3Z.TXT files differ")
    print("== CONTROL 1:", len(a), "and", len(b), "stops")
    print("notes (only the third program's rule has these):", notes or "none")
    R.finish(bad)


if __name__ == "__main__":
    main()
