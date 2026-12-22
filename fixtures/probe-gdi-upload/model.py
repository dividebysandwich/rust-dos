"""model.py [--rust] OUT.txt...: the SetDIBits cost model from the probe's logs.

The RLE streams are rebuilt as cal.c builds them and walked as the
emulator walks them (`upload_work` in the emulator's bitmap.rs), so the
fit and the charge count the same things:
    ns = fixed + entry*entries + line*lines + pixel*encoded_pixels
         + run*runs + literal*literal_pixels + packet*literal_packets
for RLE, and for uncompressed bits
    ns = fixed + entry*entries + line*lines + rate[bpp]*pixels.
A changed colour table adds `table` once.

Everything is converted to instructions: the time times the machine's
rate on the probe's game-like loop (its passes a millisecond times the
instructions one pass takes in the emulator), so a charge is what the
period CPU would have run meanwhile.
"""
import re
import sys

import numpy as np

W, H = 416, 158
# Instructions one bench pass executes in the emulator: 100,000 a ms for
# 2,000 ms over 76,743 passes (out-rd/pii-100k-main.txt).
PASS_INSTRUCTIONS = 100_000 * 2000 / 76_743

ENCODED, LITERAL, HALF_EOL, HALF_DELTA = range(4)


def rle8(width, rows, kind, n, colors):
    out = bytearray()
    for row in range(rows):
        if kind == ENCODED:
            for part in range(n):
                out += bytes([width // n + (part < width % n), (row + part * 7) % colors])
        elif kind == LITERAL:
            left = width
            while left:
                take = min(left, n)
                if take < 3:
                    out += bytes([take, row % colors])
                else:
                    out += bytes([0, take]) + bytes((row + k) % colors for k in range(take))
                    if take & 1:
                        out.append(0)
                left -= take
        elif kind == HALF_EOL:
            out += bytes([width // 2, row % colors])
        elif kind == HALF_DELTA:
            for part in range(2):
                out += bytes([width // 4, (row + part) % colors])
                if part == 0:
                    out += bytes([0, 2, width // 4, 0])
        out += b"\0\0"
    return bytes(out + b"\0\1")


def rle4(width, height, n):
    out = bytearray()
    for row in range(height):
        for part in range(n):
            out += bytes([width // n + (part < width % n),
                          ((row + part) & 15) << 4 | ((row + part + 3) & 15)])
        out += b"\0\0"
    return bytes(out + b"\0\1")


def walk(codes, four, start, lines):
    """The work of the codes in scans start..start+lines: encoded pixels,
    runs (encoded packets and deltas), literal pixels, literal packets and
    line ends. Mirrors `upload_work`."""
    end = start + lines
    w = dict(pixel=0, run=0, literal=0, packet=0, line=0)
    i, y = 0, 0
    while i + 1 < len(codes):
        n, v = codes[i], codes[i + 1]
        i += 2
        inside = start <= y < end
        if n:
            if inside:
                w["pixel"] += n
                w["run"] += 1
            continue
        if v == 0:
            if inside:
                w["line"] += 1
            y += 1
        elif v == 1:
            break
        elif v == 2:
            if i + 1 >= len(codes):
                break
            if inside:
                w["run"] += 1
            y += codes[i + 1]
            i += 2
        else:
            if inside:
                w["literal"] += v
                w["packet"] += 1
            size = (v + 1) // 2 if four else v
            i += size + (size & 1)
    return w


def rle_streams():
    """The RLE8 codes of each of `rle_cases`' cases."""
    c = {}
    for n in (2, 8, 28, 104, 208, 416):
        c[f"enc_runs{n}"] = rle8(W, H, ENCODED, n, 256)
    for w, h, n in ((1, 1, 1), (32, 32, 8), (192, 96, 8), (W, H, 8), (640, H, 8),
                    (W, 2 * H, 8), (W, 1, 8), (1, H, 1)):
        c[f"size_{w}x{h}"] = rle8(w, h, ENCODED, n, 256)
    for n in (4, 16, 208):
        c[f"lit_{n}"] = rle8(W, H, LITERAL, n, 256)
    c["cover_half_eol"] = rle8(W, H, HALF_EOL, 1, 256)
    c["cover_half_delta"] = rle8(W, H, HALF_DELTA, 1, 256)
    c["cover_half_rows"] = rle8(W, H // 2, ENCODED, 28, 256)
    c["cover_empty"] = b"\0\1"
    for e in (2, 16, 256):
        c[f"table_{e}"] = rle8(W, H, ENCODED, 28, e)
        c[f"table_{e}_1x1"] = rle8(1, 1, ENCODED, 1, e)
    base = rle8(W, H, ENCODED, 28, 256)
    for k in ("dc_window_default", "dc_window_same_palette", "dc_window_other_palette",
              "dc_window_pal_colors", "scan_lines_h-1", "scan_lines_half", "scan_start1",
              "scan_lines_h+1", "scan_lines_ffff", "bitmap_smaller", "bitmap_larger",
              "enc_runs28_again"):
        c[k] = base
    return c


def rle_case(codes, entries, start=0, lines=H, four=False):
    return dict(walk(codes, four, start, lines), entries=entries, fixed=1)


def rle_cases():
    c = {}
    for n in (2, 8, 28, 104, 208, 416):
        c[f"enc_runs{n}"] = rle_case(rle8(W, H, ENCODED, n, 256), 256)
    c["enc_runs28_again"] = c["enc_runs28"]
    for w, h, n in ((1, 1, 1), (32, 32, 8), (192, 96, 8), (W, H, 8), (640, H, 8),
                    (W, 2 * H, 8), (W, 1, 8), (1, H, 1)):
        c[f"size_{w}x{h}"] = rle_case(rle8(w, h, ENCODED, n, 256), 256, lines=h)
    for n in (4, 16, 208):
        c[f"lit_{n}"] = rle_case(rle8(W, H, LITERAL, n, 256), 256)
    c["cover_half_eol"] = rle_case(rle8(W, H, HALF_EOL, 1, 256), 256)
    c["cover_half_delta"] = rle_case(rle8(W, H, HALF_DELTA, 1, 256), 256)
    c["cover_half_rows"] = rle_case(rle8(W, H // 2, ENCODED, 28, 256), 256)
    c["cover_empty"] = rle_case(b"\0\1", 256)
    for e in (2, 16, 256):
        c[f"table_{e}"] = rle_case(rle8(W, H, ENCODED, 28, e), e)
        c[f"table_{e}_1x1"] = rle_case(rle8(1, 1, ENCODED, 1, e), e, lines=1)
    base = rle8(W, H, ENCODED, 28, 256)
    c["dc_window_default"] = rle_case(base, 256)
    c["dc_window_same_palette"] = rle_case(base, 256)
    c["dc_window_other_palette"] = rle_case(base, 256)
    c["dc_window_pal_colors"] = rle_case(base, 256)
    c["scan_lines_h-1"] = rle_case(base, 256, lines=H - 1)
    c["scan_lines_half"] = rle_case(base, 256, lines=H // 2)
    c["scan_start1"] = rle_case(base, 256, start=1, lines=H - 1)
    c["scan_lines_h+1"] = rle_case(base, 256)
    return c


FIT = [k for k in rle_cases() if not k.startswith(("dc_window_", "scan_"))]
CHECK = [k for k in rle_cases() if k not in FIT]
TERMS = ["fixed", "entries", "line", "pixel", "run", "literal", "packet"]
DEPTHS = [1, 4, 8, 16, 24, 32]


def read(path):
    cases, head = {}, {}
    for line in open(path):
        m = re.match(r"(\S+) rep=\d calls=\d+ ms=\d+ ns_per_call=(\d+) returned=(-?\d+)", line)
        if m:
            cases.setdefault(m[1], []).append(int(m[2]))
        elif line.startswith("desktop="):
            head["bpp"] = int(re.search(r"bpp=(\d+)", line)[1])
        elif line.startswith("bench"):
            head.setdefault("bench", []).append(int(re.search(r"passes=(\d+)", line)[1]) / 2000)
    return {k: min(v) for k, v in cases.items()}, head


def predict(coef, f):
    return sum(coef[t] * f[t] for t in TERMS)


def fit(cases):
    feats = rle_cases()
    names = [k for k in FIT if k in cases]
    a = np.array([[feats[k][t] for t in TERMS] for k in names], float)
    y = np.array([cases[k] for k in names], float)
    w = 1 / y
    # Least squares on relative error, no term below zero.
    free = list(range(len(TERMS)))
    while True:
        sub, *_ = np.linalg.lstsq(a[:, free] * w[:, None], y * w, rcond=None)
        if (sub >= 0).all():
            break
        free.pop(int(np.argmin(sub)))
    coef = dict.fromkeys(TERMS, 0.0)
    for k, v in zip(free, sub):
        coef[TERMS[k]] = float(v)
    return coef


def model(path):
    cases, head = read(path)
    coef = fit(cases)
    feats = rle_cases()
    errs = {k: predict(coef, feats[k]) / cases[k] - 1 for k in FIT + CHECK if k in cases}
    # Uncompressed: the RLE call terms plus a rate a pixel for each depth.
    rates = {}
    for d in DEPTHS:
        k = f"rgb{d}_set"
        if k in cases:
            entries = 1 << d if d <= 8 else 0
            rest = coef["fixed"] + coef["entries"] * entries + coef["line"] * H
            rates[d] = max(0.0, (cases[k] - rest) / (W * H))
    if "rgb8_set_topdown_half" in cases and 8 in rates:
        f = coef["fixed"] + coef["entries"] * 256 + (coef["line"] + rates[8] * W) * (H // 2)
        errs["rgb8_set_topdown_half"] = f / cases["rgb8_set_topdown_half"] - 1
    # RLE4 with the RLE8 terms.
    for n in (28, 104):
        k = f"rle4_runs{n}"
        if k in cases:
            errs[k] = predict(coef, rle_case(rle4(W, H, n), 16, four=True)) / cases[k] - 1
    # A changed colour table, over the same call with the same table.
    table = 0.0
    if "table_256_changing_1x1" in cases:
        table = max(0.0, cases["table_256_changing_1x1"] - cases["table_256_1x1"])
        f = predict(coef, feats["enc_runs28"]) + table
        errs["table_256_changing"] = f / cases["table_256_changing"] - 1
        if "rgb8_set_table_changing" in cases:
            errs["rgb8_set_table_changing"] = (
                (cases["rgb8_set"] + table) / cases["rgb8_set_table_changing"] - 1)
    # CreateDIBitmap(CBM_INIT): the creation and an upload.
    if "call_create_init" in cases:
        f = cases["call_create_empty"] + predict(coef, feats["enc_runs28"])
        errs["call_create_init"] = f / cases["call_create_init"] - 1
        if "rgb8_create_init" in cases:
            errs["rgb8_create_init"] = (
                (cases["call_create_empty"] + cases["rgb8_set"]) / cases["rgb8_create_init"] - 1)
    bench = sum(head["bench"]) / len(head["bench"])
    return dict(coef=coef, rates=rates, table=table, errs=errs, bench=bench, bpp=head["bpp"],
                drift=head["bench"][-1] / head["bench"][0] - 1 if len(head["bench"]) > 1 else 0)


def main():
    rust = "--rust" in sys.argv
    paths = [p for p in sys.argv[1:] if not p.startswith("--")]
    for path in paths:
        m = model(path)
        name = path.split("/")[-1][:-4]
        if rust:
            ipns = m["bench"] * PASS_INSTRUCTIONS / 1e6  # instructions a ns
            terms = ", ".join(f"{m['coef'][t] * ipns:.4g}" for t in TERMS)
            rates = ", ".join(f"{m['rates'].get(d, 0) * ipns:.4g}" for d in DEPTHS)
            print(f"// {name}\n[{terms}], [{rates}], {m['table'] * ipns:.0f}")
            continue
        worst = max(m["errs"].items(), key=lambda kv: abs(kv[1]))
        print(f"{name:28} bpp={m['bpp']} bench={m['bench']:.2f}/ms drift={m['drift']:+.1%} "
              f"worst={worst[0]} {worst[1]:+.1%}")
        print("   ns: " + " ".join(f"{t}={m['coef'][t]:,.2f}" for t in TERMS)
              + f" table={m['table']:,.0f}")
        print("   rate ns/px: " + " ".join(f"{d}:{r:.2f}" for d, r in m["rates"].items()))
        bad = {k: v for k, v in m["errs"].items() if abs(v) > 0.08}
        if bad:
            print("   off >8%: " + " ".join(f"{k} {v:+.0%}" for k, v in bad.items()))


if __name__ == "__main__":
    main()
