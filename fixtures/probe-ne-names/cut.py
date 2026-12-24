"""Make variants of nresdll.dll whose NE header gives another size for the
table of non-resident names. The table moves to the end of the file, so
that what follows it can be chosen."""

import struct
import sys

source, folder = sys.argv[1:]
with open(source, "rb") as f:
    dll = f.read()
ne = struct.unpack_from("<I", dll, 0x3C)[0]
size = struct.unpack_from("<H", dll, ne + 0x20)[0]
offset = struct.unpack_from("<I", dll, ne + 0x2C)[0]
table = dll[offset : offset + size]
assert table[-1] == 0 and size == len(table)
names, at = [], 0
while table[at]:
    names.append(table[at + 1 : at + 1 + table[at]])
    at += table[at] + 3
assert at + 1 == size and names[-1] == b"NONRES", names
bare = table[:-1]
junk = b"\x04JUNK\x01\x00\x00"

for name, kept, after in [
    ("WHOLE", table, b""),
    ("ZERO", bare, b"\0" * 16),
    ("JUNK", bare, junk),
    ("ORDINAL", bare[:-1], bare[-1:] + junk),
    ("NAME", bare[:-4], bare[-4:] + junk),
    ("FILEEND", bare, b""),
]:
    file = bytearray(dll)
    struct.pack_into("<H", file, ne + 0x20, len(kept))
    struct.pack_into("<I", file, ne + 0x2C, len(file))
    with open(f"{folder}/{name}.DLL", "wb") as f:
        f.write(file + kept + after)
