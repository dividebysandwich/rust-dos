#!/usr/bin/env python3
"""check.py PREFIX

Checks what FULL.EXE wrote against the rules src/win32/gdi32/bitmap.rs
gives for GetDIBits, and exits with 1 if anything breaks one.

At 16 bits, PREFIX-F8.BIN and the other files of indices (run_board.py
writes them, results/ has them) are checked against the rules for a
16-bit display's bitmap (high_color_index), value by value, and each
file's FNV-1a hash is printed, which src/win32/gdi32/get_bits_tests.rs
checks the built-in GDI's output against. F8, F4 and F1 hold every
value once; C8, C4 and C1 hold each value in an even and an odd column
of a 512x256 bitmap. P8, P4 and P1 (with DIB_PAL_COLORS), K8 (with a
BITMAPCOREHEADER, bottom up), S8 (scan lines 10 to 29, bottom up) and
B8 (from CreateBitmap) must match F's.

The log, PREFIX.txt, is checked too: each DIB_PAL_COLORS word is the
palette's entry nearest the table's colour (the least sum of squared
differences, the first of two as near), and the header fields of the
"G", "U" and "V" lines are as the caller set them, but for biSizeImage
of a call without the bits, which gets the image's size. Each of those
lines must be in the log. Without the files of indices (a run at
another depth), only the log is checked.
"""
import os
import sys

# The 16 colours of the 4-bit table, as (red, green, blue).
VGA = [
    (0x00, 0x00, 0x00), (0x80, 0x00, 0x00), (0x00, 0x80, 0x00), (0x80, 0x80, 0x00),
    (0x00, 0x00, 0x80), (0x80, 0x00, 0x80), (0x00, 0x80, 0x80), (0xC0, 0xC0, 0xC0),
    (0x80, 0x80, 0x80), (0xFF, 0x00, 0x00), (0x00, 0xFF, 0x00), (0xFF, 0xFF, 0x00),
    (0x00, 0x00, 0xFF), (0xFF, 0x00, 0xFF), (0x00, 0xFF, 0xFF), (0xFF, 0xFF, 0xFF),
]
GREY_COST = 850
LEVELS = [0x00, 0x20, 0x40, 0x60, 0x80, 0xA0, 0xC0, 0xFF]
# The tables of a 16-bit display's bitmap at 8, 4 and 1 bits.
TABLES = {
    8: [(LEVELS[i >> 5], LEVELS[i >> 2 & 7], [0x00, 0x40, 0x80, 0xFF][i & 3])
        for i in range(256)],
    4: VGA,
    1: [(0, 0, 0), (0xFF, 0xFF, 0xFF)],
}
# The default palette's 20 colours, as (red, green, blue).
DEFAULT = [
    (0x00, 0x00, 0x00), (0x80, 0x00, 0x00), (0x00, 0x80, 0x00), (0x80, 0x80, 0x00),
    (0x00, 0x00, 0x80), (0x80, 0x00, 0x80), (0x00, 0x80, 0x80), (0xC0, 0xC0, 0xC0),
    (0xC0, 0xDC, 0xC0), (0xA6, 0xCA, 0xF0), (0xFF, 0xFB, 0xF0), (0xA0, 0xA0, 0xA4),
    (0x80, 0x80, 0x80), (0xFF, 0x00, 0x00), (0x00, 0xFF, 0x00), (0xFF, 0xFF, 0x00),
    (0x00, 0x00, 0xFF), (0xFF, 0x00, 0xFF), (0x00, 0xFF, 0xFF), (0xFF, 0xFF, 0xFF),
]
# full.c's logical palette: entries 200 to 215 repeat 40 to 55.
LOGICAL = []
for k in range(256):
    f = k - 160 if 200 <= k < 216 else k
    LOGICAL.append(((f * 53 + 7) & 255, (f * 97 + 31) & 255, (f * 29 + 200) & 255))
# The palette in the DC of each kind of DIB_PAL_COLORS line.
PALETTES = {"P": DEFAULT, "D": DEFAULT, "Q": LOGICAL, "R": LOGICAL}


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


def fnv32(data):
    h = 0x811C9DC5
    for b in data:
        h = (h ^ b) * 16777619 & 0xFFFFFFFF
    return h


def rule_at(v, bpp, x):
    # The 1-bit rule depends on the column; the others don't.
    if bpp == 1:
        green = 63 if x % 2 == 0 else 31
        return int((v >> 10 & 63) + 4 * (v >> 5 & green) + 2 * (v & 31) >= 120)
    return rule(v, bpp)


def nearest(palette, color):
    """The first entry with the least sum of squared differences, and
    whether another entry is as near."""
    d = [sum((a - b) ** 2 for a, b in zip(e, color)) for e in palette]
    least = min(d)
    return d.index(least), d.count(least) > 1


def line_key(head, fields):
    """What tells a line of the palette and header calls from the others
    of its kind."""
    if head[0][0] == "U":
        return (head[0], head[1], head[2], fields.get("mark", ""))
    if head[0][0] == "V":
        return (*head[:4], fields.get("mark", ""))
    return (head[0],)


def wanted(sixteen):
    """The lines FULL.EXE logs, as line_key gives them: at 16 bits all
    the parts, at another depth only the V lines. A part whose call
    went wrong before it logged anything shows as missing lines."""
    keys = {(f"V{s}", bpp, usage, bits, mark) for s in "mabcdefgihw"
            for bpp in ("8", "4", "1", "16", "24", "32", "16f", "32f")
            for usage in (("rgb", "pal") if len(bpp) == 1 else ("rgb",))
            for bits in ("nobits", "bits") for mark in ("1", "5555", "0")}
    if sixteen:
        keys |= {(f"{kind}{bpp}",) for kind in "PDQRG" for bpp in (8, 4, 1)}
        keys |= {(f"U{bpp}", usage, bits, mark) for bpp in (8, 4, 1)
                 for usage in ("rgb", "pal") for bits in ("nobits", "bits")
                 for mark in ("1", "5555")}
    return keys


def quads(table):
    return bytes(b for r, g, b_ in table for b in (b_, g, r, 0))


def word_bytes(words):
    return b"".join(w.to_bytes(2, "little") for w in words)


def check_bits(prefix):
    """The files of indices: how many break a rule, and F's files."""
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
    for key, want in (("P8", f8), ("P4", files["F4"]), ("P1", files["F1"]),
                      ("K8", bottom_up), ("S8", scans), ("B8", f8)):
        same = open(f"{prefix}-{key}.BIN", "rb").read() == want
        bad += not same
        print(f"{key}: {'matches' if same else 'differs from'} F{key[1]}")
    return bad, files


def check_log(prefix, files):
    """The log's palette words and header fields: how many lines break
    a rule."""
    hashes = {bpp: fnv32(files[f"F{bpp}"]) for bpp in (8, 4, 1)} if files else {}
    expected = {(name, bpp): [nearest(palette, c) for c in TABLES[bpp]]
                for name, palette in PALETTES.items() for bpp in (8, 4, 1)}
    lines = open(f"{prefix}.txt").read().splitlines()
    bad = seen = 0
    found = set()
    for n, line in enumerate(lines):
        head = line.split()
        if not head or len(head[0]) != 2 or head[0][0] not in "PDQRGUV":
            continue
        kind = head[0][0]
        fields = dict(f.split("=") for f in head[1:] if "=" in f)
        found.add(line_key(head, fields))
        if kind in PALETTES:
            if "written" not in fields:
                continue
            bpp = int(head[0][1])
            words = []
            k = n + 1
            while k < len(lines) and lines[k].startswith("  words:"):
                words += [int(w, 16) for w in lines[k].split()[1:]]
                k += 1
            want = expected[kind, bpp]
            wrong = [i for i, w in enumerate(words) if w != want[i][0]]
            ties = sum(t for _, t in want)
            same = int(fields["hash"], 16) == hashes[bpp]
            ok = (len(words) == 1 << bpp and not wrong and same
                  and int(fields["written"]) == 1 << bpp and fields["clrused"] == "0"
                  and fields["sizeimage"] == "aaaa")
            print(f"{kind}{bpp}: {len(words)} words, {len(wrong)} not the nearest"
                  f" ({ties} with a tie), written {fields['written']},"
                  f" indices {'match' if same else 'differ from'} F{bpp}")
            for i in wrong[:8]:
                print(f"  word {i}: Windows {words[i]}, nearest {want[i][0]}")
        elif kind == "G":
            bpp = int(head[0][1])
            ok = (int(fields["table"], 16) == fnv32(quads(TABLES[bpp]))
                  and int(fields["hash"], 16) == hashes[bpp]
                  and int(fields["quads"]) == 1 << bpp)
            print(f"G{bpp}: table and indices {'as' if ok else 'differ from'} F{bpp}'s")
        else:
            # U lines: the 256x256 16-bit bitmap; V lines: 64x64 bitmaps
            # of other kinds. Two kinds of call may fail, and their failed
            # calls are only reported: w, the 256x256 bitmap read with a
            # 64x64 header (#4417), and, on an 8-bit desktop, the
            # monochrome and the display's bitmaps read with
            # DIB_PAL_COLORS at 4 or 1 bits with biClrUsed 5555 (#4767).
            # Every other call must succeed and give all its lines.
            if kind == "U":
                bpp, usage, bits = int(head[0][1]), head[1], head[2]
                width, mark, fields_header = 256, fields["mark"], False
            else:
                if head[1] == "none":
                    print(f"{head[0]}: Windows made no such bitmap")
                    ok = False
                    bad += 1
                    continue
                bpp, usage, bits = int(head[1].rstrip("f")), head[2], head[3]
                width, mark, fields_header = 64, fields["mark"], head[1].endswith("f")
            may_fail = head[0] == "Vw" or (
                head[0] in ("Vm", "Vh") and usage == "pal" and bpp in (4, 1)
                and mark == "5555" and not lines[0].startswith("bits=16 "))
            if fields["get"] == "0" and may_fail:
                print(f"{line[:30]}: failed, header left as set:"
                      f" {fields['clrused'] == mark and fields['clrimportant'] == '6666'}")
                continue
            image = (width * bpp + 31) // 32 * 4 * width
            ok = (int(fields["get"]) == width
                  and fields["clrused"] == mark and fields["clrimportant"] == "6666"
                  and fields["xpels"] == "7777" and fields["ypels"] == "8888"
                  and int(fields["sizeimage"], 16) == (
                      image if bits == "nobits" else 0 if mark == "0" else 0xAAAA)
                  and int(fields["written"]) == (1 << bpp if bpp <= 8 else
                                                 3 if fields_header else 0))
            if kind == "U":
                table = (word_bytes(w for w, _ in expected["P", bpp]) if usage == "pal"
                         else quads(TABLES[bpp]))
                ok = (ok and int(fields["table"], 16) == fnv32(table)
                      and int(fields["hash"], 16) == (hashes[bpp] if bits == "bits" else 0))
            print(f"{line[:30]}: {'header as set' if ok else 'differs'}")
        bad += not ok
        seen += 1
    sixteen = bool(lines) and lines[0].startswith("bits=16 ")
    missing = sorted(wanted(sixteen) - found)
    for key in missing[:8]:
        print(f"  missing: {' '.join(key)}")
    print(f"{seen} lines of the palette and header calls checked, {len(missing)} missing")
    return bad + len(missing) + (seen == 0)


def check_gdb(prefix):
    """gdb.c's log: its reads with the bits leave the header's markers,
    and each M line follows the header rules. CreateBitmaps of a depth
    that is neither 1 nor the display's fail on 98 SE (get=0, header as
    set); Wine's 32-bit BI_BITFIELDS section (f) isn't made."""
    lines = open(f"{prefix}.txt", encoding="latin-1").read().splitlines()
    desktop = next(int(l.split("bits=")[1].split()[0]) for l in lines if " bits=" in l)
    bad = seen = 0
    made = {}
    for line in lines:
        head = line.split()
        fields = dict(x.split("=", 1) for x in head if "=" in x)
        if len(head) > 2 and head[2].startswith("get") and "=" in head[2]:
            seen += 1
            ok = (head[2].split("=")[1] == "1" and fields["clrused"] == "1"
                  and fields["sizeimage"] == "aaaa" and fields["clrimportant"] == "6666"
                  and fields["xpels"] == "7777" and fields["ypels"] == "8888")
            bad += not ok
            if not ok:
                print(f"{line}: differs")
            continue
        if len(head) < 3 or head[0] != "win32" or head[1][:1] != "M":
            continue
        name = head[1][1:]
        if head[2] == "none":
            if name != "f":
                print(f"{head[1]}: Windows made no such bitmap")
                bad += 1
            continue
        seen += 1
        made[name] = made.get(name, 0) + 1
        bpp, usage, bits, mark = int(head[2]), head[3], head[5], fields["mark"]
        preset = "0" if mark == "0" else "aaaa"
        if name in ("4", "8", "24", "32") and int(name) != desktop:
            ok = (fields["get"] == "0" and fields["clrused"] == mark
                  and fields["sizeimage"] == preset and fields["written"] == "0")
        else:
            image = (16 * bpp + 31) // 32 * 4 * 2
            size = image if bits == "nobits" else int(preset, 16)
            table = (1 << bpp) * (1 if usage == "pal" else 2) if bpp <= 8 else 0
            ok = (fields["get"] == "2" and fields["clrused"] == mark
                  and fields["clrimportant"] == "6666" and fields["xpels"] == "7777"
                  and fields["ypels"] == "8888" and int(fields["sizeimage"], 16) == size
                  and int(fields["written"]) == table and fields["bitcount"] == str(bpp)
                  and fields["compression"] == "0")
        if not ok:
            print(f"{line}: differs")
            bad += 1
    short = {n: c for n, c in made.items() if c != 144}
    for name in ("m", "h", "s"):
        if name not in made:
            short[name] = 0
    for name, count in short.items():
        print(f"M{name}: {count} lines, not 144")
    for line in lines:
        if line.startswith("win32 Z"):
            print(line)
    print(f"{seen} header lines of gdb.c checked, {bad} differ, {len(short)} bitmaps short")
    return bad + len(short) + (seen == 0)


prefix = sys.argv[1]
if os.path.basename(prefix).startswith("gdb"):
    sys.exit(1 if check_gdb(prefix) else 0)
bad, files = check_bits(prefix) if os.path.exists(f"{prefix}-F8.BIN") else (0, None)
bad += check_log(prefix, files)
sys.exit(1 if bad else 0)
