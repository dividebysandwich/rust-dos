"""Prints src/win32/gdi32/raster_charsets.rs's table from the log of
RCHARS.EXE.

    python table.py results-win98se-86box.txt
"""
import re
import sys

PAGES = {238: 1250, 204: 1251, 161: 1253, 162: 1254, 186: 1257}
FACES = {
    "System": "SYSTEM_FACE",
    "Fixedsys": "FIXEDSYS_FACE",
    "MS Sans Serif": "SANS_FACE",
    "MS Serif": "SERIF_FACE",
    "Courier": "COURIER_FACE",
    "Small Fonts": "SMALL_FACE",
}

with open(sys.argv[1], encoding="ascii") as f:
    lines = [line.rstrip("\n") for line in f]
for i, line in enumerate(lines):
    m = re.match(r"(.+) set (\d+) (height .*)", line)
    if not m or int(m[2]) not in PAGES:
        continue
    words = m[3].split()
    n = dict(zip(words[::2], words[1::2]))
    widths = " ".join(lines[i + 1 : i + 9]).split()[32:]
    assert len(widths) == 224
    print("    Raster {")
    print(f"        page: {PAGES[int(m[2])]},")
    print(f"        face: {FACES[m[1]]},")
    for name in ("height", "ascent", "internal", "average"):
        print(f"        {name}: {n[name]},")
    print(f"        max: Some({n['max']}),")
    print(f"        default: {n['default']},")
    if len(set(widths)) == 1:
        print(f"        widths: [{widths[0]}; 224],")
    else:
        print("        widths: [")
        for at in range(0, 224, 28):
            print("            " + "".join(f"{w}," for w in widths[at : at + 28]))
        print("        ],")
    print("    },")
