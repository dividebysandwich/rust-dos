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
SetDIBits of the same size, as a fixed cost and one a pixel, and the
same less the blit that rust-dos charges for it (`draw.rs`'s I486 and
PENTIUM_II costs, the machine taken from the log's name).

From CALV16's and CALU16's logs (#4741), the costs `dib_costs.rs` takes
from them: each drawing call's cost a pixel beyond the conversion, the
blit and, for StretchDIBits, the colour table's second match, of RLE
codes and of uncompressed bits (`draw`); a code passed over below the
part of RLE codes drawn (`skip`); StretchDIBits that scales (`scale`);
and uncompressed bits into a monochrome bitmap (`mono`). A StretchDIBits
into a bitmap, and one that scales a source of 16,000 pixels or more,
took the step (#4731) in most runs: it is taken off where a case took
it, and printed, not charged.

    python fit_wfw.py results/486-trio64-w16-wfw311.txt \\
        results/w31-486-trio64-w16-8-wfw311.txt \\
        results/v-486-trio64-w16-8-wfw311.txt \\
        results/u-486-trio64-w16-8-wfw311.txt
"""
import os
import sys

import numpy as np

import model

W, H = model.W, model.H
# The default palette's 20 entries: the table's black is its first,
# white its last, the ramp's colours none of them.
DEFAULT = 20


# rust-dos's blit costs (src/win32/gdi32/draw.rs, I486 and PENTIUM_II):
# a call's ns, ps a byte and ps a line, to the screen and into a bitmap.
BLIT = {
    "486": {"screen": (49_800, 42_570, 245_000), "memory": (43_300, 11_540, 318_000)},
    "pii": {"screen": (12_500, 18_000, 0), "memory": (10_700, 2_200, 0)},
}
# What a stretched blit to the screen adds a byte, in ps, at up to 8 and
# up to 16 bits a pixel (draw.rs's `stretch`), none above.
STRETCH = {"486": (27_200, 32_000), "pii": (0, 0)}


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
        blit = BLIT["pii" if "pii" in os.path.basename(args[1]) else "486"]
        for call, target in (("to_window", "screen"), ("stretch", "memory"),
                             ("stretch_window", "screen")):
            pts = []
            for w, h in ((192, 96), (416, 158)):
                k = f"{call}_{w}x{h}"
                if k in calls and f"set_{w}x{h}" in calls:
                    fixed, byte, line = blit[target]
                    ns = fixed + w * h * bpp / 8 * byte / 1000 + h * line / 1000
                    more = calls[k] - calls[f"set_{w}x{h}"]
                    pts.append((w * h, more, more - ns))
            if len(pts) == 2:
                (x1, y1, d1), (x2, y2, d2) = pts
                px = (y2 - y1) / (x2 - x1)
                print(f"  {call:15} {(y1 - px * x1) / 1e6:7.3f} ms and {px:6.1f} ns a pixel"
                      " more than SetDIBits")
                px = (d2 - d1) / (x2 - x1)
                print(f"  draw {call:10} {(d1 - px * x1) / 1e6:7.3f} ms and {px:6.1f} ns a pixel"
                      " more than SetDIBits and the blit")
        if len(args) > 3:
            mach = "pii" if "pii" in os.path.basename(args[2]) else "486"
            fit_more(c, bpp, mach, args[2], args[3])


def blit_ns(mach, bpp, target, w, h, stretched=False):
    fixed, byte, line = BLIT[mach][target]
    if stretched and target == "screen" and bpp <= 16:
        byte += STRETCH[mach][0 if bpp <= 8 else 1]
    return fixed + w * h * bpp / 8 * byte / 1000 + h * line / 1000


def fit_more(c, bpp, mach, v_path, u_path):
    """The costs of CALV16's and CALU16's cases (#4741)."""
    calls, _ = model.read(v_path)
    calls.update(model.read(u_path)[0])

    def table(n):
        compare = c.get("compare", 0) * compares(f"table_{n}", n) if n <= 256 else 0
        return c["color"] * n + compare

    # Uncompressed bits: a line and a pixel of 1, 4 and 8 bits beyond the
    # call and the table, from SetDIBits at six sizes. One line cost for
    # the three; that of RLE codes (`line`) misses tall pictures by 1.4%.
    sizes = ((1, 1), (16, 16), (192, 96), (W, H), (16, 256), (128, 128))
    rows, ys, totals = [], [], []
    for i, (b, n) in enumerate(((1, 2), (4, 16), (8, 256))):
        for w, h in sizes:
            took = calls[f"rgb{b}_set_{w}x{h}"]
            row = [h, 0.0, 0.0, 0.0]
            row[1 + i] = w * h
            rows.append(row)
            ys.append(took - c["call"] - table(n))
            totals.append(took)
    a, y, t = np.array(rows), np.array(ys), np.array(totals)
    coef, *_ = np.linalg.lstsq(a / t[:, None], y / t, rcond=None)
    worst = max(abs(a @ coef - y) / t)
    print(f"  rgb line   {coef[0]:12.1f} ns, a pixel of 1, 4 and 8 bits"
          f" {coef[1]:.1f}, {coef[2]:.1f}, {coef[3]:.1f} ns"
          f" (misses a call by {worst:.1%} or less)")

    # The step: the dearest bitmap CALV16 made, if it took one.
    step = max(t for k, t in calls.items()
               if k.startswith("make_compatible_") and k[16].isdigit())
    print(f"  step       {step / 1e6:12.3f} ms (the dearest make_compatible_)")

    # Each call's fixed cost and its cost a pixel drawn, of RLE codes and
    # of bits: the whole pictures at 192x96 and 416x158, and the 4- and
    # 8-bit DIBs of 16x16, 16x256 and 128x128 drawn whole.
    cases = [(kind, w, h, f"{kind}_{{}}_{w}x{h}", f"{kind}_draw_set_{w}x{h}")
             for kind in ("rle8", "rle4", "rgb8", "rgb4")
             for w, h in ((192, 96), (416, 158))]
    cases += [(kind, w, h, f"{kind}_part_{{}}_whole_{w}x{h}", f"{kind}_set_{w}x{h}")
              for kind in ("rgb8", "rgb4") for w, h in ((16, 16), (16, 256), (128, 128))]
    for call, target in (("to_window", "screen"), ("stretch", "memory"),
                         ("stretch_window", "screen")):
        rows, ys, totals = [], [], []
        for kind, w, h, name, base in cases:
            n = 16 if kind.endswith("4") else 256
            took = calls[name.format(call)]
            rest = took - calls[base] - blit_ns(mach, bpp, target, w, h)
            if call != "to_window" and bpp == 8:
                rest -= table(n)
            if call == "stretch" and rest > step / 2:
                rest -= step
            rle = kind.startswith("rle")
            rows.append([1.0, w * h * rle, w * h * (not rle)])
            ys.append(rest)
            totals.append(took)
        a, y, t = np.array(rows), np.array(ys), np.array(totals)
        coef, *_ = np.linalg.lstsq(a / t[:, None], y / t, rcond=None)
        worst = max(abs(a @ coef - y) / t)
        print(f"  draw {call:15} {coef[0] / 1e3:8.1f} us, rle {coef[1]:7.1f},"
              f" rgb {coef[2]:7.1f} ns a pixel (misses a call by {worst:.1%} or less)")

    # RLE codes passed over below the part drawn.
    per = []
    for kind, four in (("rle8", False), ("rle4", True)):
        codes = model.rle4(W, H, 28) if four else model.rle8(W, H, model.ENCODED, 28, 256)
        wk = model.walk(codes, four, 0, 142)
        passed = wk["run"] + wk["line"] + wk["packet"]
        low = calls[f"{kind}_part_to_window_16x16_at_0"]
        high = calls[f"{kind}_part_to_window_16x16_at_142"]
        per.append((high - low) / passed)
    print(f"  skip       {sum(per) / 2:12.1f} ns a code ({per[0]:.1f}, {per[1]:.1f})")

    # Scaling, to the window and into a bitmap: beyond the conversion of
    # the source, the table's second match and the blit, a source pixel
    # read for each line drawn and a pixel drawn, and the step. Into a
    # bitmap 104x40 to 416x160 is left out: the bitmap of 416x158 clips
    # it, and it took far more than any other case.
    scales = ((96, 48, 192, 96), (104, 40, 416, 160), (W, H, W, H // 2),
              (W // 2, H, W, H), (W, H // 2, W, H), (W // 2, H // 2, W, H),
              (W, H, W // 2, H // 2))
    for call, target, label in (("stretch_window", "screen", "scale"),
                                ("stretch", "memory", "scale_bitmap")):
        rows, ys, totals = [], [], []
        for kind in ("rgb8", "rle8"):
            for sw, sh, dw, dh in scales:
                if target == "memory" and (sw, sh) == (104, 40):
                    continue
                k = f"{kind}_scale_{call}_{sw}x{sh}_to_{dw}x{dh}"
                base = calls.get(f"{kind}_scale_set_{sw}x{sh}")
                if k not in calls or base is None:
                    continue
                rest = calls[k] - base - blit_ns(mach, bpp, target, dw, dh, True)
                if bpp == 8:
                    rest -= table(256)
                rows.append([1.0, dh * sw, dw * dh, 0.0])
                ys.append(rest)
                totals.append(calls[k])
        a, y, t = np.array(rows), np.array(ys), np.array(totals)
        # Which cases took the step, of the size the log's bitmaps took:
        # of each choice, the one whose fit, with no cost below 0, misses
        # the cases by least.
        best = None
        for took in range(1 << len(y)):
            a[:, 3] = [(took >> i) & 1 for i in range(len(y))]
            coef, *_ = np.linalg.lstsq(a[:, :3] / t[:, None], (y - a[:, 3] * step) / t,
                                       rcond=None)
            if (coef < 0).any():
                continue
            worst = max(abs(a[:, :3] @ coef + a[:, 3] * step - y) / t)
            if best is None or worst < best[0]:
                best = (worst, took, coef)
        worst, took, coef = best
        a[:, 3] = [(took >> i) & 1 for i in range(len(y))]
        # A fixed cost of a step or more is taken as one step more that
        # every case took, which the shim leaves out (#4731). Whether a
        # call took the step at all isn't logged, so this stops at one;
        # what is left stays in the fixed cost (#4757).
        if coef[0] > step / 2:
            coef[0] -= step
            a[:, 3] += 1
        coef = np.append(coef, step)
        worst = max(abs(a @ coef - y) / t)
        print(f"  {label:10} {coef[0] / 1e6:12.4f} ms, {coef[1]:.1f} ns a source pixel a line,"
              f" {coef[2]:.1f} ns a pixel drawn, step {coef[3] / 1e6:.3f} ms,"
              f" {int(a[:, 3].sum())} in {len(y)} cases (misses a call by {worst:.1%} or less)")

    # Uncompressed bits into a monochrome bitmap.
    rows, ys = [], []
    for k, t in calls.items():
        if not (k.startswith("mono_rgb") and "_set_" in k):
            continue
        b = int(k[8])
        w, h = (int(x) for x in k.rsplit("_", 1)[1].split("x"))
        rows.append([1, 1 << b, h] + [w * h if b == d else 0 for d in (1, 4, 8)])
        ys.append(t)
    a, y = np.array(rows, float), np.array(ys, float)
    coef, *_ = np.linalg.lstsq(a / y[:, None], np.ones(len(y)), rcond=None)
    worst = max(abs(r @ coef / m - 1) for r, m in zip(a, y))
    names = ("call", "color", "line", "rgb1", "rgb4", "rgb8")
    print(f"  mono, {len(y)} cases, worst {worst:.1%}: "
          + ", ".join(f"{n} {x:.1f}" for n, x in zip(names, coef)) + " ns")


if __name__ == "__main__":
    main(sys.argv[1:])
