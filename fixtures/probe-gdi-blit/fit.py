#!/usr/bin/env python3
"""Fit a blit's time to a fixed cost and a cost a byte, from the logs of
BLT16.EXE and BLT32.EXE in results/, and print each case's measured and
modelled time, less the loop's own time (`timer`) where the log has
it. The fixed cost is the 1x1 blit's; the cost a byte is the
least-squares fit, through the origin, of the larger blits' time past
it, the bytes being those of the desktop's depth. Each case's time is
the faster of its two runs.

    python3 fit.py results/blt16-486-trio64-8.txt ...
"""
import re
import sys

LINE = re.compile(r"(\w+?)_(\d+)x(\d+) rep=\d+ calls=\d+ ms=\d+ ns_per_call=(\d+)")


def parse(path):
    bpp, cases = 8, {}
    for line in open(path, encoding="latin-1"):
        m = re.search(r"bpp=(\d+)", line)
        if m:
            bpp = int(m.group(1))
        m = LINE.match(line.strip())
        if m:
            key = (m.group(1), int(m.group(2)), int(m.group(3)))
            ns = int(m.group(4))
            cases[key] = min(ns, cases.get(key, ns))
    return bpp, cases


def fit(bpp, cases, kind):
    sizes = sorted((w * h, w, h) for k, w, h in cases if k == kind)
    if not sizes:
        return None
    fixed = cases[(kind, 1, 1)]
    big = [(w * h * bpp // 8, cases[(kind, w, h)] - fixed) for _, w, h in sizes if w * h > 1]
    num = sum(b * t for b, t in big)
    den = sum(b * b for b, _ in big)
    return fixed, (num / den if den else 0.0)


def main(paths):
    for path in paths:
        bpp, cases = parse(path)
        # The loop's own time, with its timeGetTime, where the log has it.
        timer = cases.pop(("timer", 0, 0), 0)
        cases = {k: ns - timer for k, ns in cases.items()}
        print(f"{path} ({bpp} bits a pixel, the loop {timer / 1000:.1f} us taken off)")
        for kind in ("window", "memory"):
            got = fit(bpp, cases, kind)
            if not got:
                continue
            fixed, byte = got
            print(f"  {kind}: {fixed / 1000:.1f} us a call, {byte:.2f} ns a byte")
            for (k, w, h), ns in sorted(cases.items()):
                if k != kind:
                    continue
                model = fixed + byte * w * h * bpp // 8
                off = (model - ns) / ns * 100
                print(f"    {w}x{h}: {ns / 1000:9.1f} us, model {model / 1000:9.1f} ({off:+.1f}%)")
        for (k, w, h), ns in sorted(cases.items()):
            if k not in ("window", "memory"):
                print(f"  {k} {w}x{h}: {ns / 1000:.1f} us")


if __name__ == "__main__":
    main(sys.argv[1:])
