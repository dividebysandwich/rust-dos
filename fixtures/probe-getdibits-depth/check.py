#!/usr/bin/env python3
"""check.py PREFIX

Checks what FULL.EXE wrote (run_board.py's PREFIX-F8.BIN and the rest,
as in results/) against the rules src/win32/gdi32/bitmap.rs gives for
GetDIBits of a 16-bit display's bitmap (high_color_index), value by
value, and prints each file's FNV-1a hash, which
src/win32/gdi32/get_bits_tests.rs checks the built-in GDI's output
against. F8, F4 and F1 hold every value once; C8, C4 and C1 hold each
value in an even and an odd column of a 512x256 bitmap. P8 (with
DIB_PAL_COLORS), K8 (with a BITMAPCOREHEADER, bottom up), S8 (scan
lines 10 to 29, bottom up) and B8 (from CreateBitmap) must match F8.
Exits with 1 if a value breaks a rule.
"""
import sys

# The 16 colours of the 4-bit table, as (red, green, blue).
VGA = [
    (0x00, 0x00, 0x00), (0x80, 0x00, 0x00), (0x00, 0x80, 0x00), (0x80, 0x80, 0x00),
    (0x00, 0x00, 0x80), (0x80, 0x00, 0x80), (0x00, 0x80, 0x80), (0xC0, 0xC0, 0xC0),
    (0x80, 0x80, 0x80), (0xFF, 0x00, 0x00), (0x00, 0xFF, 0x00), (0xFF, 0xFF, 0x00),
    (0x00, 0x00, 0xFF), (0xFF, 0x00, 0xFF), (0x00, 0xFF, 0xFF), (0xFF, 0xFF, 0xFF),
]
GREY_COST = 850


def rule(v, bpp):
    r, g, b = v >> 11 & 31, v >> 5 & 63, v & 31
    if bpp == 8:
        return (r >> 2) << 5 | (g >> 3) << 2 | b >> 3
    if bpp == 4:
        pixel = (r << 3, (g >> 1) << 3, b << 3)
        best = None
        for i, entry in enumerate(VGA):
            d = sum((p - e) ** 2 for p, e in zip(pixel, entry)) + (GREY_COST if i == 7 else 0)
            if best is None or d <= best[0]:
                best = (d, i)
        return best[1]
    # MonoRule::Masks565, with the pixel's column, v's low byte.
    green = 63 if v % 2 == 0 else 31
    return int((v >> 10 & 63) + 4 * (v >> 5 & green) + 2 * (v & 31) >= 120)


def index(data, bpp, width, x, y):
    per = 8 // bpp
    stride = (width * bpp + 31) // 32 * 4
    byte = data[y * stride + x // per]
    shift = 8 - bpp * (x % per + 1)
    return byte >> shift & (1 << bpp) - 1


def fnv1a(data):
    h = 0xCBF29CE484222325
    for b in data:
        h = (h ^ b) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return h


def rule_at(v, bpp, x):
    # The 1-bit rule depends on the column; the others don't.
    if bpp == 1:
        green = 63 if x % 2 == 0 else 31
        return int((v >> 10 & 63) + 4 * (v >> 5 & green) + 2 * (v & 31) >= 120)
    return rule(v, bpp)


prefix = sys.argv[1]
files = {}
bad = 0
for name, bpp, width in (("F", 8, 256), ("F", 4, 256), ("F", 1, 256),
                         ("C", 8, 512), ("C", 4, 512), ("C", 1, 512)):
    key = f"{name}{bpp}"
    data = files[key] = open(f"{prefix}-{key}.BIN", "rb").read()
    wrong = []
    for y in range(256):
        for x in range(width):
            v = y * 256 + (x if width == 256 else x // 2)
            if index(data, bpp, width, x, y) != rule_at(v, bpp, x):
                wrong.append((x, y, v))
    bad += len(wrong)
    print(f"{key}: {len(wrong)} pixels break the rule, FNV-1a {fnv1a(data):016x}")
    for x, y, v in wrong[:8]:
        print(f"  ({x}, {y}) {v:04X}: Windows {index(data, bpp, width, x, y)},"
              f" rule {rule_at(v, bpp, x)}")
f8 = files["F8"]
bottom_up = b"".join(f8[(255 - y) * 256:(256 - y) * 256] for y in range(256))
scans = b"".join(f8[(255 - s) * 256:(256 - s) * 256] for s in range(10, 30))
for key, want in (("P8", f8), ("K8", bottom_up), ("S8", scans), ("B8", f8)):
    same = open(f"{prefix}-{key}.BIN", "rb").read() == want
    bad += not same
    print(f"{key}: {'matches' if same else 'differs from'} F8")
sys.exit(1 if bad else 0)
