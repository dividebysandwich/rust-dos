"""Fold a log of DDTEXT.EXE: the interfaces that gave a mode's same row
share one line, and so do the widths next to each other that gave the same
result (`5-8:16` for `5:16 6:16 7:16 8:16`). Usage: python fold.py LOG"""

import re
import sys

rows = {}


def widths(values):
    """The row's caps, then its runs of widths with equal results."""
    caps, runs = "", []
    if found := re.match(r" gets caps \w+", values):
        caps, values = found[0], values[found.end() :]
    for width, result in re.findall(r"(?<= )(\d+):(.*?)(?= \d+:| GetDC|$)", values):
        # A surface that gives no DC logs the error before its pitch.
        if runs and runs[-1][2] == result:
            runs[-1][1] = width
        else:
            runs.append([width, width, result])
    errors = " ".join(sorted(set(re.findall(r"GetDC \w+", values))))
    text = " ".join(f"{a}:{r}" if a == b else f"{a}-{b}:{r}" for a, b, r in runs)
    return f"{caps} {errors + ', ' if errors else ''}{text}"


def flush():
    for (what, values), interfaces in rows.items():
        print(f"  IDirectDraw {' '.join(interfaces)}, {what}:{widths(values)}")
    rows.clear()


for line in open(sys.argv[1], encoding="ascii"):
    line = line.rstrip()
    row = re.match(r"  IDirectDraw(\d), (.*?):(.*)", line)
    if row:
        rows.setdefault(row.groups()[1:], []).append(row[1])
    else:
        flush()
        print(line)
flush()
