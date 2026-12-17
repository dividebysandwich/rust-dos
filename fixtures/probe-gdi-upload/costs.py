"""costs.py [--rust OUT.rs] [--check]: the emulator's upload cost table
from the probe's logs in results/.

For each CPU family it fits, in nanoseconds, then converts to the
instructions the family ran meanwhile on the probe's game-like loop:
  display[depth]  SetDIBits into a bitmap of the display's format, at
                  a desktop of 8, 16, 24 and 32 bits a pixel:
      rle8, rle4  fixed, a color table entry, a line end, an encoded
                  pixel, a run (or delta), a literal pixel, a literal
                  packet (model.walk, which the emulator's rle_work is)
      rgb[bpp]    fixed, a line, a pixel, for 1 to 32 bits a pixel
      table       a new color table: fixed, an entry
      init        CreateDIBitmap(CBM_INIT) over making the bitmap and a
                  SetDIBits into it: fixed, a pixel
      init_mono   the same of a monochrome bitmap (CALM32.EXE)
  other[kind][source]  fixed and a pixel, into a monochrome bitmap and
                  DIB sections of 1 to 32 bits, for each source format
  refused[source]  SetDIBits into a bitmap Windows 9x can't convert into
  failed          SetDIBits that fails on its scan range or the bitmap's
                  size, then with 16-bit lines from 0x8000: of 8-bit bits,
                  24-bit bits and RLE8 (CALF32.EXE on the Trio64)
  win16           what a Win16 program's SetDIBits takes less than a
                  Win32 one's (CAL16.EXE against CAL32.EXE): for an image
                  of up to 64 KB, of more, and an RLE run
  failed16        `failed` for a Win16 program (CALF16.EXE)
  refused16       `refused` for a Win16 program, of 8-bit bits, 24-bit
                  bits and RLE8 (CALF16.EXE)
--check prints each case's measured and modelled time.
"""
import re
import subprocess
import sys
from pathlib import Path

import numpy as np

import model

OUT = Path(__file__).parent / "results"
W, H = model.W, model.H
DEPTHS = [8, 16, 24, 32]
SOURCES = ["rgb1", "rgb4", "rgb8", "rgb16", "rgb24", "rgb32", "rle4", "rle8"]
KINDS = ["bitmap1"] + [f"section{d}" for d in (1, 4, 8, 16, 24, 32)]

# Each family's runs: its name in the logs, and the card of each depth's
# runs (the Trio64 has no 24 bits, the ViRGE no 32).
FAMILIES = [
    ("I486 (486DX2-66)", "486", {8: "trio64", 16: "trio64", 24: "virge", 32: "trio64"}),
    ("Pentium (133)", "p133", {8: "virge", 16: "virge", 24: "virge", 32: "trio64"}),
    ("PentiumMmx (233)", "mmx233", {8: "virge", 16: "virge", 24: "virge", 32: "trio64"}),
    ("K6_2 (300)", "k6300", {8: "virge", 16: "virge", 24: "virge", 32: "trio64"}),
    ("PentiumPro (200)", "ppro200", {8: "virge", 16: "virge", 24: "virge", 32: "trio64"}),
    ("PentiumII (350)", "pii350", {8: "virge", 16: "virge", 24: "virge", 32: "trio64"}),
]


def read(path):
    """Cases' least ns a call and their return values, and the bench."""
    cases, bench = {}, []
    if not path.exists():
        return None, None
    for line in open(path):
        m = re.match(r"(\S+) rep=\d calls=\d+ ms=\d+ ns_per_call=(\d+) returned=(-?\d+)", line)
        if m:
            cases[m[1]] = min(cases.get(m[1], 1 << 62), int(m[2]))
        elif line.startswith("bench"):
            bench.append(int(re.search(r"passes=(\d+)", line)[1]) / 2000)
    return cases, (sum(bench) / len(bench) if bench else None)


def base_log(fam, card, depth):
    suffix = "" if depth == 8 else f"-{depth}bpp"
    return OUT / f"{fam}-{card}-w32{suffix}.txt"


def rle4_literal(width, rows, n):
    out = bytearray()
    for row in range(rows):
        left = width
        while left:
            take = min(left, n)
            if take < 3:
                out += bytes([take, (row & 15) * 17])
            else:
                size = (take + 1) // 2
                out += bytes([0, take]) + bytes(size) + (b"\0" if size & 1 else b"")
            left -= take
        out += b"\0\0"
    return bytes(out + b"\0\1")


def rle4_cases():
    c = {}
    for n in (2, 8, 28, 104, 208):
        c[f"rle4_enc_runs{n}"] = model.rle_case(model.rle4(W, H, n), 16, four=True)
    for n in (4, 16, 208):
        c[f"rle4_lit_{n}"] = model.rle_case(rle4_literal(W, H, n), 16, four=True)
    c["rle4_size_1x1"] = model.rle_case(model.rle4(1, 1, 1), 16, lines=1, four=True)
    c["rle4_size_192x96"] = model.rle_case(model.rle4(192, 96, 8), 16, lines=96, four=True)
    half = model.rle4(W, H // 2, 28)
    c["rle4_cover_half_rows"] = model.rle_case(half, 16, four=True)
    c["rle4_runs28"] = c["rle4_enc_runs28"]
    c["rle4_runs104"] = c["rle4_enc_runs104"]
    return c


def lstsq(rows, ys, nonneg=True, relative=True):
    """Least squares on relative error (or absolute), terms kept at 0 or
    above."""
    a, y = np.array(rows, float), np.array(ys, float)
    w = 1 / y if relative else np.ones_like(y)
    free = list(range(a.shape[1]))
    while True:
        sub, *_ = np.linalg.lstsq(a[:, free] * w[:, None], y * w, rcond=None)
        if not nonneg or (sub >= 0).all():
            break
        free.pop(int(np.argmin(sub)))
    coef = [0.0] * a.shape[1]
    for k, v in zip(free, sub):
        coef[k] = float(v)
    return coef, a @ np.array(coef)


def fit_terms(cases, feats):
    names = [k for k in feats if k in cases]
    rows = [[feats[k][t] for t in model.TERMS] for k in names]
    coef, pred = lstsq(rows, [cases[k] for k in names])
    return coef, {k: (cases[k], p) for k, p in zip(names, pred)}


def display(fam, card, depth, all_checks):
    checks = {}
    r = _display(fam, card, depth, checks)
    all_checks.update({f"{depth:2}-bit {k}": v for k, v in checks.items()})
    return r


def _display(fam, card, depth, checks):
    base, bench = read(base_log(fam, card, depth))
    extra, _ = read(OUT / f"x-{fam}-{card}-{depth}.txt")
    if base is None or extra is None:
        return None
    # RLE8: the base probe's cases.
    feats = {k: v for k, v in model.rle_cases().items() if k in model.FIT}
    rle8, chk = fit_terms(base, feats)
    checks.update({f"rle8 {k}": v for k, v in chk.items()})
    for k in model.CHECK:
        if k in base:
            checks[f"rle8 {k} (not fitted)"] = (base[k], sum(
                c * model.rle_cases()[k][t] for c, t in zip(rle8, model.TERMS)))
    # RLE4: the extra probe's cases and the base probe's two.
    both = {**base, **extra}
    rle4, chk = fit_terms(both, rle4_cases())
    checks.update({f"rle4 {k}": v for k, v in chk.items()})
    # Uncompressed: three sizes, fixed + line + pixel.
    rgb = []
    for bpp in (1, 4, 8, 16, 24, 32):
        pts = [(1, 1, extra.get(f"rgb{bpp}_size_1x1")),
               (192, 96, extra.get(f"rgb{bpp}_size_192x96")),
               (W, H, base.get(f"rgb{bpp}_set"))]
        rows = [[1, h, w * h] for w, h, t in pts if t]
        coef, pred = lstsq(rows, [t for *_, t in pts if t])
        for (w, h, t), p in zip([p for p in pts if p[2]], pred):
            checks[f"rgb{bpp} {w}x{h}"] = (t, p)
        rgb.append(coef)
    if "rgb8_set_topdown_half" in base:
        f, line, pixel = rgb[2]
        checks["rgb8 topdown half (not fitted)"] = (base["rgb8_set_topdown_half"],
                                                    f + line * (H // 2) + pixel * W * (H // 2))
    # A new color table: 1x1 calls with and without one, of 2, 16 and 256.
    rows, ys = [], []
    for e in (2, 16, 256):
        a = extra if e < 256 else base
        if f"table_{e}_changing_1x1" in a and f"table_{e}_1x1" in a:
            rows.append([1, e])
            ys.append(a[f"table_{e}_changing_1x1"] - a[f"table_{e}_1x1"])
    table, pred = lstsq(rows, ys, relative=False) if rows else ([0.0, 0.0], [])
    for (_, e), y, p in zip(rows, ys, pred):
        checks[f"new table of {e}"] = (y, p)
    # CBM_INIT: what it takes over making the bitmap and the upload.
    rows, ys = [], []
    for w, h in ((1, 1), (192, 96), (W, H)):
        for src in ("rle8", "rgb8", "rgb24"):
            init, empty = extra.get(f"init_{src}_{w}x{h}"), extra.get(f"empty_{src}_{w}x{h}")
            if init is None or empty is None:
                continue
            if src == "rle8":
                codes = model.rle8(w, h, model.ENCODED, 28 if w > 1 else 1, 256)
                f = model.rle_case(codes, 256, lines=h)
                upload = sum(c * f[t] for c, t in zip(rle8, model.TERMS))
            else:
                fixed, line, pixel = rgb[2 if src == "rgb8" else 4]
                upload = fixed + line * h + pixel * w * h
            rows.append([1, w * h])
            ys.append(init - empty - upload)
    init, pred = lstsq(rows, ys, relative=False)
    for (_, px), y, p in zip(rows, ys, pred):
        checks[f"CBM_INIT extra {px} px"] = (y, p)
    # CBM_INIT of a monochrome bitmap, from 1-bit bits of a black and
    # white table (CALM32.EXE): over making it and a SetDIBits of the
    # same bits into a monochrome bitmap, both measured.
    mono, _ = read(OUT / f"m-{fam}-{card}-w32-{depth}.txt")
    rows, ys = [], []
    for w, h in ((1, 1), (192, 96), (W, H)):
        k = f"rgb1_{w}x{h}"
        if mono and all(f"mono_{c}_{k}" in mono for c in ("init", "empty", "set")):
            rows.append([1, w * h])
            ys.append(mono[f"mono_init_{k}"] - mono[f"mono_empty_{k}"] - mono[f"mono_set_{k}"])
    init_mono, pred = lstsq(rows, ys, relative=False)
    for (_, px), y, p in zip(rows, ys, pred):
        checks[f"CBM_INIT monochrome extra {px} px"] = (y, p)
    return dict(rle8=rle8, rle4=rle4, rgb=rgb, table=table, init=init,
                init_mono=init_mono), bench


def failed(fam):
    """SetDIBits calls that fail (the FAILS probe, Trio64, 8-bit
    desktop): on the scan range or the bitmap's size, and on 16-bit
    line counts past 0x7FFF; of 8-bit bits, 24-bit bits and RLE8."""
    f, _ = read(OUT / f"f2-{fam}-trio64-8.txt")
    kinds = ("rgb8", "rgb24", "rle8")
    sizes = [float(np.mean([f[f"fail_{k}_{w}"] for w in ("start_past", "narrower", "shorter")]))
             for k in kinds]
    lines = [float(f[f"fail_{k}_lines8000"]) for k in kinds]
    return [sizes, lines]


def failed16(fam):
    """`failed` of a Win16 program. Its uncompressed bits of 0xFFFF lines
    end the program, so the line counts past 0x7FFF are 0x8000's, as
    `failed`'s are."""
    f, _ = read(OUT / f"f16-{fam}-trio64-8.txt")
    kinds = ("rgb8", "rgb24", "rle8")
    sizes = [float(np.mean([f[f"fail_{k}_{w}"] for w in ("start_past", "narrower", "shorter")]))
             for k in kinds]
    lines = [float(f[f"fail_{k}_lines8000"]) for k in kinds]
    return [sizes, lines]


def refused16(fam):
    """`refused` of a Win16 program, into a 16-bit bitmap at an 8-bit
    desktop: of 8-bit bits, 24-bit bits and RLE8. It isn't Win32's less
    the Win16 saving: Win16 refuses uncompressed bits in 3.7 us on the
    Pentium II, where Win32 takes 25."""
    f, _ = read(OUT / f"f16-{fam}-trio64-8.txt")
    return [float(f[f"fail_{k}_bitmap16"]) for k in ("rgb8", "rgb24", "rle8")]


def image_sizes():
    """The bytes of each base case's image, its RLE codes or its bits:
    SetDIBits', the other calls left out."""
    c = {}
    for k, codes in model.rle_streams().items():
        c[k] = len(codes)
    c["rle4_runs28"] = len(model.rle4(W, H, 28))
    c["rle4_runs104"] = len(model.rle4(W, H, 104))
    for d in (1, 4, 8, 16, 24, 32):
        c[f"rgb{d}_set"] = (W * d + 31) // 32 * 4 * H
    for k in ("rgb8_set_table_changing", "rgb8_set_topdown", "rgb8_set_topdown_half"):
        c[k] = (W * 8 + 31) // 32 * 4 * H
    return c


def win16(fam, card, checks):
    """What a Win16 program's SetDIBits takes less than a Win32 one's, in
    each family's base cases: a constant for images up to 64 KB, a larger
    one past that, where Win32 hands GDI more than one 64 KB segment (the
    whole image counts, also for a call of fewer lines), and an amount an
    RLE run or delta, which the Pentium and Pentium Pro show."""
    w16, _ = read(OUT / f"{fam}-{card}-w16.txt")
    w32, _ = read(OUT / f"{fam}-{card}-w32.txt")
    sizes = image_sizes()
    feats = {**model.rle_cases(), **rle4_cases()}
    names = [k for k in sizes if k in w16 and k in w32]
    rows = [[float(sizes[k] <= 0x10000), float(sizes[k] > 0x10000),
             float(feats[k]["run"]) if k in feats else 0.0] for k in names]
    # Least squares on the error relative to each case's Win16 time.
    a = np.array(rows) / np.array([[w16[k]] for k in names])
    y = np.array([(w32[k] - w16[k]) / w16[k] for k in names])
    saved = [max(0.0, float(v)) for v in np.linalg.lstsq(a, y, rcond=None)[0]]
    for k, r in zip(names, rows):
        checks[f"win16 {k}"] = (w16[k], w32[k] - sum(c * x for c, x in zip(saved, r)))
    return saved


def other(fam, checks):
    """Monochrome bitmaps (extra probe, 8-bit desktop) and DIB sections
    (sections probe, a fresh DC a case)."""
    card = "trio64" if fam == "486" else "virge"
    extra, _ = read(OUT / f"x-{fam}-{card}-8.txt")
    sections, _ = read(OUT / f"y-{fam}-{card}-8.txt")
    extra = extra or {}
    table, refused = [], []
    for kind in KINDS:
        src_log = extra if kind == "bitmap1" else sections
        row = []
        for s in SOURCES:
            small = src_log.get(f"to_{kind}_{s}_1x1") if src_log else None
            big = src_log.get(f"to_{kind}_{s}_{W}x{H}") if src_log else None
            if small is None or big is None:
                row.append(None)
                continue
            px = W * H if s.startswith("rgb") else W * H  # full coverage
            pixel = max(0.0, (big - small) / (px - 1))
            row.append([float(small - pixel), pixel])
            checks[f"{kind} {s}"] = (big, small - pixel + pixel * px)
        table.append(row)
    for s in SOURCES:
        vals = [extra.get(f"to_bitmap{d}_{s}_{W}x{H}") for d in (4, 16, 24, 32)]
        vals = [v for v in vals if v]
        refused.append(float(np.mean(vals)) if vals else None)
    return table, refused


def main():
    rust = sys.argv[sys.argv.index("--rust") + 1] if "--rust" in sys.argv else None
    check = "--check" in sys.argv
    pass_ins = model.PASS_INSTRUCTIONS
    families = []
    for title, fam, cards in FAMILIES:
        checks = {}
        disp, bench = {}, None
        for d in DEPTHS:
            r = display(fam, cards[d], d, checks)
            if r is None:
                print(f"{title}: no {d}-bit runs", file=sys.stderr)
                continue
            disp[d], b = r
            bench = bench or b
        base8, bench8 = read(base_log(fam, cards[8], 8))
        if not disp:
            continue
        oth, refused = other(fam, checks)
        families.append((title, fam, cards, bench8, disp, oth, refused, failed(fam),
                         win16(fam, cards[8], checks), failed16(fam), refused16(fam)))
        if check:
            print(f"== {title}: bench {bench8:.2f} passes/ms = "
                  f"{bench8 * pass_ins:,.0f} instructions/ms")
            worst = sorted(checks.items(),
                           key=lambda kv: -abs(kv[1][1] - kv[1][0]) / max(abs(kv[1][0]), 20_000))
            for k, (t, p) in worst[:14]:
                print(f"   {k:40} measured {t / 1000:10.1f} us  model {p / 1000:10.1f}  "
                      f"{(p - t) / 1000:+9.1f} us")
    if rust:
        write_rust(rust, families)


def fmt(x):
    t = f"{x:.4g}"
    return t if any(c in t for c in ".e") else t + ".0"


def write_rust(path, families):
    pass_ins = model.PASS_INSTRUCTIONS
    out = ["//! Generated by fixtures/probe-gdi-upload/costs.py from the probe's",
           "//! logs in that folder: do not edit. Instructions of the period CPU,",
           "//! as `upload` describes.",
           "",
           "pub struct Device {",
           "    /// RLE8 and RLE4: fixed, a color table entry, a line end, an",
           "    /// encoded pixel, a run or delta, a literal pixel, a literal packet.",
           "    pub rle8: [f64; 7],",
           "    pub rle4: [f64; 7],",
           "    /// Uncompressed of 1, 4, 8, 16, 24 and 32 bits: fixed, a line, a pixel.",
           "    pub rgb: [[f64; 3]; 6],",
           "    /// A new color table: fixed, an entry.",
           "    pub table: [f64; 2],",
           "    /// The first upload into a new bitmap over a later one: fixed, a pixel.",
           "    pub init: [f64; 2],",
           "    /// CreateDIBitmap(CBM_INIT) of a monochrome bitmap over making it and",
           "    /// an upload into it: fixed, a pixel.",
           "    pub init_mono: [f64; 2],",
           "}",
           "",
           "pub struct Costs {",
           "    /// Into the display's format at 8, 16, 24 and 32 bits a pixel.",
           "    pub display: [Device; 4],",
           "    /// Into a monochrome bitmap, then DIB sections of 1, 4, 8, 16, 24",
           "    /// and 32 bits, from uncompressed DIBs of 1, 4, 8, 16, 24 and 32",
           "    /// bits, RLE4 and RLE8: fixed, a pixel.",
           "    pub other: [[[f64; 2]; 8]; 7],",
           "    /// Into a bitmap Windows can't convert into, which fails, from",
           "    /// each source format.",
           "    pub refused: [f64; 8],",
           "    /// A SetDIBits that fails on its scan range or the bitmap's size,",
           "    /// then one of 16-bit lines past 0x7FFF that sets nothing: from",
           "    /// bits of up to 8 bits a pixel, of more, and RLE codes.",
           "    pub failed: [[f64; 3]; 2],",
           "    /// What a Win16 program's call takes less: for an image of up to",
           "    /// 64 KB, of more, and an RLE run or delta.",
           "    pub win16: [f64; 3],",
           "    /// `failed` for a Win16 program.",
           "    pub failed16: [[f64; 3]; 2],",
           "    /// `refused` for a Win16 program: from bits of up to 8 bits a",
           "    /// pixel, of more, and RLE codes.",
           "    pub refused16: [f64; 3],",
           "}",
           "",
           "/// I486, Pentium, PentiumMmx, K6_2, PentiumPro, PentiumII.",
           "pub const COSTS: [Costs; 6] = ["]
    for (title, fam, cards, bench, disp, oth, refused, fail, saved16, fail16,
         refuse16) in families:
        k = bench * pass_ins / 1e6  # instructions a ns
        out.append(f"    // {title}: {bench * pass_ins:,.0f} instructions a ms.")
        out.append("    Costs {")
        out.append("        display: [")
        for d in DEPTHS:
            m = disp[d]
            out.append(f"            // {d} bits, {cards[d]}")
            out.append("            Device {")
            out.append(f"                rle8: [{', '.join(fmt(c * k) for c in m['rle8'])}],")
            out.append(f"                rle4: [{', '.join(fmt(c * k) for c in m['rle4'])}],")
            out.append("                rgb: [")
            for row in m["rgb"]:
                out.append(f"                    [{', '.join(fmt(c * k) for c in row)}],")
            out.append("                ],")
            out.append(f"                table: [{', '.join(fmt(c * k) for c in m['table'])}],")
            out.append(f"                init: [{', '.join(fmt(c * k) for c in m['init'])}],")
            out.append("                init_mono: ["
                       f"{', '.join(fmt(c * k) for c in m['init_mono'])}],")
            out.append("            },")
        out.append("        ],")
        out.append("        other: [")
        for kind, row in zip(KINDS, oth):
            cells = ", ".join(f"[{fmt(c[0] * k)}, {fmt(c[1] * k)}]" for c in row)
            out.append(f"            // {kind}")
            out.append(f"            [{cells}],")
        out.append("        ],")
        out.append(f"        refused: [{', '.join(fmt(r * k) for r in refused)}],")
        out.append("        failed: [" + ", ".join(
            "[" + ", ".join(fmt(v * k) for v in row) + "]" for row in fail) + "],")
        out.append(f"        win16: [{', '.join(fmt(v * k) for v in saved16)}],")
        out.append("        failed16: [" + ", ".join(
            "[" + ", ".join(fmt(v * k) for v in row) + "]" for row in fail16) + "],")
        out.append(f"        refused16: [{', '.join(fmt(v * k) for v in refuse16)}],")
        out.append("    },")
    out.append("];")
    Path(path).write_text("\n".join(out) + "\n")
    # In rustfmt's layout, as a new Rust file has to be (AGENTS.md).
    subprocess.run(["rustfmt", "--edition", "2024", path], check=True)


if __name__ == "__main__":
    main()
