"""Writes the probe's disc, an ISO 9660 image: make_disc.py DISC.ISO

Every file starts on the sector after the last one's end, in this order.
Its sectors hold their own number, so a wrong read shows."""

import struct
import sys

S = 2048
MB = 1024 * 1024
FILES = [
    ("PAD0.BIN", 8 * MB),
    ("A.BIN", 2 * MB),
    ("PAD1.BIN", 60 * MB),
    ("B.BIN", 2 * MB),
    ("PAD2.BIN", 20 * MB),
    ("C.BIN", 4 * MB),
    ("PAD3.BIN", 20 * MB),
    ("S1.BIN", 5 * S),
    ("S2.BIN", 5 * S),
    ("S3.BIN", 5 * S),
    ("PAD4.BIN", 20 * MB),
    ("D.BIN", 2 * MB),
    ("PAD5.BIN", 20 * MB),
    ("E.BIN", 8 * MB),
]
DATE = bytes([97, 1, 1, 0, 0, 0, 0])


def both(fmt, v):
    return struct.pack("<" + fmt, v) + struct.pack(">" + fmt, v)


def record(name, lba, size, folder=False):
    n = 33 + len(name) + (len(name) + 1) % 2
    r = bytes([n, 0]) + both("I", lba) + both("I", size) + DATE
    r += bytes([2 if folder else 0, 0, 0]) + both("H", 1) + bytes([len(name)]) + name
    return r.ljust(n, b"\0")


lba, files = 24, []
for name, size in FILES:
    files.append((name, lba, size))
    lba += size // S
total = lba + 150

root = record(b"\0", 20, S, True) + record(b"\1", 20, S, True)
for name, at, size in sorted(files):
    root += record(name.encode() + b";1", at, size)
assert len(root) <= S

pvd = bytearray(S)
pvd[0:7] = b"\1CD001\1"
pvd[8:72] = b" " * 32 + b"CDREADTIME".ljust(32)
pvd[80:88] = both("I", total)
pvd[120:132] = both("H", 1) + both("H", 1) + both("H", S)
pvd[132:140] = both("I", 10)
pvd[140:144] = struct.pack("<I", 18)
pvd[148:152] = struct.pack(">I", 19)
pvd[156:190] = record(b"\0", 20, S, True)
pvd[190:813] = b" " * 623
pvd[813:881] = (b"0" * 16 + b"\0") * 4
pvd[881] = 1

with open(sys.argv[1], "wb") as f:
    f.write(bytes(16 * S))
    f.write(pvd)
    f.write((b"\xffCD001\1").ljust(S, b"\0"))
    f.write((b"\1\0" + struct.pack("<IH", 20, 1) + b"\0\0").ljust(S, b"\0"))
    f.write((b"\1\0" + struct.pack(">IH", 20, 1) + b"\0\0").ljust(S, b"\0"))
    f.write(root.ljust(S, b"\0"))
    for n in range(21, total):
        f.write(struct.pack("<I", n) * (S // 4))
