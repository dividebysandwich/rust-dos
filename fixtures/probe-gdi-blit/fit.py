#!/usr/bin/env python3
"""Fit a blit's time to a fixed cost, a cost a byte and a cost a line,
from the logs of BLT16.EXE and BLT32.EXE in results/, and print each
case's measured and modelled time, less the loop's own time (`timer`)
where the log has it. The fixed cost is the 1x1 blit's; the costs a
byte and a line are the least-squares fit of the larger blits' time
past it, the bytes being those of the desktop's depth. A kind with
fewer than three larger sizes gets a cost a byte only. Each case's
time is the faster of its two runs. A case whose call returned 0 is
flagged.

    python3 fit.py results/blt16-486-trio64-8.txt ...
"""
import re
import sys

LINE = re.compile(
    r"([a-z_]+?)_(\d+)x(\d+)(?:_from_(\d+)x(\d+))? rep=\d+ calls=\d+ ms=\d+ ns_per_call=(\d+)"
    r"(?: returned=(-?\d+))?"
)
FITTED = ("window", "memory", "from_window", "within", "pattern", "pattern_memory")


def parse(path):
    bpp, cases, failed = 8, {}, set()
    for line in open(path, encoding="latin-1"):
        m = re.search(r"bpp=(\d+)", line)
        if m:
            bpp = int(m.group(1))
        m = LINE.match(line.strip())
        if not m:
            continue
        kind = m.group(1)
        if m.group(4):
            kind += f"_from_{m.group(4)}x{m.group(5)}"
        key = (kind, int(m.group(2)), int(m.group(3)))
        ns = int(m.group(6))
        cases[key] = min(ns, cases.get(key, ns))
        if m.group(7) == "0" and kind != "empty":
            failed.add(key)
    return bpp, cases, failed


def solve(rows):
    """Least squares of t = a * bytes + b * lines, through the origin."""
    sxx = sum(x * x for x, _, _ in rows)
    sxy = sum(x * y for x, y, _ in rows)
    syy = sum(y * y for _, y, _ in rows)
    sxt = sum(x * t for x, _, t in rows)
    syt = sum(y * t for _, y, t in rows)
    det = sxx * syy - sxy * sxy
    return (sxt * syy - syt * sxy) / det, (syt * sxx - sxt * sxy) / det


def fit(bpp, cases, kind):
    if (kind, 1, 1) not in cases:
        return None
    fixed = cases[(kind, 1, 1)]
    sizes = sorted((w * h, w, h) for k, w, h in cases if k == kind)
    rows = [(w * h * bpp / 8, h, cases[(kind, w, h)] - fixed) for _, w, h in sizes if w * h > 1]
    if not rows:
        return None
    if len(rows) < 3:
        byte = sum(x * t for x, _, t in rows) / sum(x * x for x, _, _ in rows)
        return fixed, byte, 0.0
    byte, line = solve(rows)
    return fixed, byte, line


def main(paths):
    for path in paths:
        bpp, cases, failed = parse(path)
        # The loop's own time, with its timeGetTime, where the log has it.
        timer = cases.pop(("timer", 0, 0), 0)
        cases = {k: ns - timer for k, ns in cases.items()}
        print(f"{path} ({bpp} bits a pixel, the loop {timer / 1000:.1f} us taken off)")
        for key in sorted(failed):
            print(f"  FAILED: {key[0]} {key[1]}x{key[2]} returned 0")
        fitted = set()
        for kind in FITTED:
            got = fit(bpp, cases, kind)
            if not got:
                continue
            fixed, byte, line = got
            print(f"  {kind}: {fixed / 1000:.1f} us a call, {byte:.2f} ns a byte,"
                  f" {line / 1000:.3f} us a line")
            for (k, w, h), ns in sorted(cases.items()):
                if k != kind:
                    continue
                fitted.add((k, w, h))
                model = fixed + (byte * w * h * bpp / 8 + line * h if w * h > 1 else 0)
                off = (model - ns) / ns * 100
                print(f"    {w}x{h}: {ns / 1000:9.1f} us, model {model / 1000:9.1f} ({off:+.1f}%)")
        for (k, w, h), ns in sorted(cases.items()):
            if (k, w, h) not in fitted:
                print(f"  {k} {w}x{h}: {ns / 1000:.1f} us")


if __name__ == "__main__":
    main(sys.argv[1:])
