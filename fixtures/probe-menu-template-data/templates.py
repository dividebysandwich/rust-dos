"""Write the menu templates of menutpl.c: old.bin and ex.bin with 8-bit text
for the 16-bit program, old32.bin and ex32.bin with UTF-16 text. With `patch
FILE`, make the resources of the type 104h in a program menus (type 4)."""
import struct
import sys

POPUP, END, OWNERDRAW, SEPARATOR, GRAYED, BITMAP = 0x10, 0x80, 0x100, 0x800, 1, 4
SUB = [(OWNERDRAW, 106, "In", None), (0, 109, "Plain in", None)]
ITEMS = [
    (OWNERDRAW, 101, "One", None),
    (OWNERDRAW, 102, "", None),
    (OWNERDRAW | SEPARATOR, 103, "Sep", None),
    (OWNERDRAW | GRAYED, 104, "Gray", None),
    (OWNERDRAW, 105, "Sub", SUB),
    (0, 107, "Plain", None),
    (BITMAP, 108, "Bitmap", None),
    (OWNERDRAW, 110, "Last", None),
]


def text(s, wide):
    return (s + "\0").encode("utf-16-le" if wide else "latin-1")


def old(items, wide):
    out = b""
    for i, (flags, id, s, sub) in enumerate(items):
        end = END if i == len(items) - 1 else 0
        if sub:
            out += struct.pack("<H", flags | POPUP | end) + text(s, wide) + old(sub, wide)
        else:
            out += struct.pack("<HH", flags | end, id) + text(s, wide)
    return out


def ex(items, wide, base):
    """The items of a MENUEX template that start at `base`. The 16-bit form
    is the one Windows 95's RC writes: a byte of flags, no alignment."""
    out = b""
    for i, (flags, id, s, sub) in enumerate(items):
        info = (END if i == len(items) - 1 else 0) | (1 if sub else 0)
        kind, state = flags & ~GRAYED, 3 if flags & GRAYED else 0
        if wide:
            out += struct.pack("<LLLH", kind, state, id, info) + text(s, True)
            out += b"\0" * (-(base + len(out)) % 4)
            if sub:
                out += struct.pack("<L", 0)
                out += ex(sub, True, base + len(out))
        else:
            out += struct.pack("<LLHB", kind, state, id, info) + text(s, False)
            if sub:
                out += struct.pack("<L", 0) + ex(sub, False, 0)
    return out


if sys.argv[1:2] == ["patch"]:
    data = bytearray(open(sys.argv[2], "rb").read())
    if data[struct.unpack_from("<I", data, 0x3C)[0]:][:2] == b"NE":
        ne = struct.unpack_from("<I", data, 0x3C)[0]
        at = ne + struct.unpack_from("<H", data, ne + 0x24)[0] + 2
        assert struct.unpack_from("<H", data, at)[0] == 0x8104
        struct.pack_into("<H", data, at, 0x8004)
    else:
        at = data.find(struct.pack("<LLLHHL", 0, 0, 0, 0, 1, 0x104)[:16] + struct.pack("<L", 0x104))
        assert at >= 0
        struct.pack_into("<L", data, at + 16, 4)
    open(sys.argv[2], "wb").write(data)
else:
    for name, wide in (("", False), ("32", True)):
        head = [[(POPUP, 0, "Bar", ITEMS)]][0]
        open(f"old{name}.bin", "wb").write(struct.pack("<HH", 0, 0) + old(head, wide))
        head = [(0, 0, "Bar", ITEMS)]
        open(f"ex{name}.bin", "wb").write(struct.pack("<HHL", 1, 4, 0) + ex(head, wide, 8))
