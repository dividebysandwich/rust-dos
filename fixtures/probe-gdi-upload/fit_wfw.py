#!/usr/bin/env python3
"""fit_wfw.py CAL.txt [CALW.txt]: Windows for Workgroups 3.11's costs
as `src/win32/shims/win31/dib_costs.rs` charges them, from a log of
`CAL16.EXE` or `CALS16.EXE` and, for the calls that draw, one of
`CALW16.EXE` from the same machine and depth.

SetDIBits of RLE8 codes is fitted by least squares on the relative
error to a call's cost, a line's, an encoded pixel's, a run's, a
literal pixel's, a literal packet's and a colour's of the table, and on
a desktop of 256 colours a cost for each entry of the DC's palette that
a colour was compared with (up to its own, or all of them). The cases
`model.py` rebuilds give the work; `dc_window_pal_colors` gives a
DIB_PAL_COLORS entry. RLE4's two cases give what an encoded pixel and
a run take more than RLE8's, and each uncompressed case its cost a
pixel once the call's, the lines' and the table's are taken off.

From CALW16's log: each drawing call at 192x96 and 416x158 less the
SetDIBits of the same size, as a fixed cost and one a pixel.

    python fit_wfw.py results/486-trio64-w16-wfw311.txt \\
        results/w31-486-trio64-w16-8-wfw311.txt
"""
import os
import sys

import numpy as np

import model

W, H = model.W, model.H
# The default palette's 20 entries: the table's black is its first,
# white its last, the ramp's colours none of them.
DEFAULT = 20


def compares(case, entries):
    if case == "dc_window_same_palette":
        return sum(i + 1 for i in range(256))
    if case == "dc_window_other_palette":
        return 256 * 256
    if entries == 2:
        return 1 + DEFAULT
    return 1 + DEFAULT + (entries - 2) * DEFAULT


def fit_rle8(cases, palette):
    terms = ["call", "line", "pixel", "run", "literal", "packet", "color", "pal_entry"]
    if palette:
        terms.append("compare")
    rows, names, ys = [], [], []
    for k, f in model.rle_cases().items():
        if k not in cases or k.startswith("scan_"):
            continue
        pal = k == "dc_window_pal_colors"
        n = f["entries"]
        row = [f["fixed"], f["line"], f["pixel"], f["run"], f["literal"], f["packet"],
               0 if pal else n, n if pal else 0]
        if palette:
            row.append(0 if pal else compares(k, n))
        rows.append(row)
        names.append(k)
        ys.append(cases[k])
    a, y = np.array(rows, float), np.array(ys, float)
    w = 1 / y
    coef, *_ = np.linalg.lstsq(a * w[:, None], y * w, rcond=None)
    c = dict(zip(terms, coef))
    worst = max(abs(r @ coef / m - 1) for r, m in zip(a, y))
    return c, worst, len(names)


def refused(path, case):
    """Whether every run of `case` returned 0 lines."""
    returned = [line.split("returned=")[1].split()[0] for line in open(path)
                if line.startswith(case + " ") and "returned=" in line]
    return bool(returned) and all(r == "0" for r in returned)


def main(args):
    cases, head = model.read(args[0])
    bpp = head["bpp"]
    palette = bpp == 8
    c, worst, n = fit_rle8(cases, palette)
    print(f"{args[0]}: {bpp} bits a pixel, {n} RLE8 cases, worst {worst:.1%}")
    for k, v in c.items():
        print(f"  {k:10} {v:12.1f} ns")
    base = c["call"] + c["line"] * H

    # RLE4, two cases: its codes as cal.c builds them.
    r4 = {}
    for runs in (28, 104):
        k = f"rle4_runs{runs}"
        if k in cases:
            wk = model.walk(model.rle4(W, H, runs), True, 0, H)
            rle8 = (base + c["pixel"] * wk["pixel"]
                    + c["run"] * wk["run"] + c["literal"] * wk["literal"]
                    + c["packet"] * wk["packet"])
            t16 = c["color"] * 16 + c.get("compare", 0) * compares("table_16", 16)
            r4[runs] = (cases[k] - rle8 - t16, wk["pixel"], wk["run"])
    if len(r4) == 2:
        (y1, p1, n1), (y2, p2, n2) = r4[28], r4[104]
        a = np.array([[p1, n1], [p2, n2]], float)
        px, run = np.linalg.solve(a, [y1, y2])
        print(f"  rle4_pixel {px:12.1f} ns\n  rle4_run   {run:12.1f} ns")

    # Uncompressed: the table is 2, 16 and 256 colours for 1, 4 and 8
    # bits, none above.
    for b, e in ((1, 2), (4, 16), (8, 256), (16, 0), (24, 0), (32, 0)):
        k = f"rgb{b}_set"
        if k not in cases:
            continue
        if refused(args[0], k):
            print(f"  rgb{b:<2}      refused: returned 0 in {cases[k] / 1e6:.3f} ms")
            continue
        t = c["color"] * e + (c.get("compare", 0) * compares(f"table_{e}", e) if e else 0)
        rest = cases[k] - base - t
        print(f"  rgb{b:<2}      {rest / (W * H):12.1f} ns a pixel ({cases[k] / 1e6:.2f} ms)")

    if len(args) > 1 and os.path.exists(args[1]):
        calls, _ = model.read(args[1])
        for call in ("to_window", "stretch", "stretch_window"):
            pts = []
            for w, h in ((192, 96), (416, 158)):
                k = f"{call}_{w}x{h}"
                if k in calls and f"set_{w}x{h}" in calls:
                    pts.append((w * h, calls[k] - calls[f"set_{w}x{h}"]))
            if len(pts) == 2:
                (x1, y1), (x2, y2) = pts
                px = (y2 - y1) / (x2 - x1)
                print(f"  {call:15} {(y1 - px * x1) / 1e6:7.3f} ms and {px:6.1f} ns a pixel"
                      " more than SetDIBits")


if __name__ == "__main__":
    main(sys.argv[1:])
