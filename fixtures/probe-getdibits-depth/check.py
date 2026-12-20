#!/usr/bin/env python3
"""check.py F8.BIN F4.BIN F1.BIN

Checks what FULL.EXE wrote (run_board.py's NAME-F8.BIN, NAME-F4.BIN
and NAME-F1.BIN) against the rules src/win32/gdi32/bitmap.rs gives for
GetDIBits of a 16-bit display's bitmap (high_color_index), value by
value, and prints each file's FNV-1a hash, which
src/win32/gdi32/get_bits_tests.rs checks the built-in GDI's output
against. Exits with 1 if a value breaks a rule.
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


def index(data, bpp, v):
    per = 8 // bpp
    byte = data[v // per]
    shift = 8 - bpp * (v % per + 1)
    return byte >> shift & (1 << bpp) - 1


def fnv1a(data):
    h = 0xCBF29CE484222325
    for b in data:
        h = (h ^ b) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return h


bad = 0
for path, bpp in zip(sys.argv[1:4], (8, 4, 1)):
    data = open(path, "rb").read()
    wrong = [v for v in range(65536) if index(data, bpp, v) != rule(v, bpp)]
    bad += len(wrong)
    print(f"{bpp} bits: {len(wrong)} values break the rule, FNV-1a {fnv1a(data):016x}")
    for v in wrong[:8]:
        print(f"  {v:04X}: Windows {index(data, bpp, v)}, rule {rule(v, bpp)}")
sys.exit(1 if bad else 0)
