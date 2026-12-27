"""Make variants of nresdll.dll and nresimp.exe whose NE header gives
another size for the table of non-resident names. The table moves to the
end of the file, so that what follows it can be chosen."""

import struct
import sys

folder = sys.argv[1]


def read(name):
    """The file, its NE header's place, and its table and the names there."""
    with open(f"{folder}/{name}", "rb") as f:
        file = f.read()
    ne = struct.unpack_from("<I", file, 0x3C)[0]
    size = struct.unpack_from("<H", file, ne + 0x20)[0]
    offset = struct.unpack_from("<I", file, ne + 0x2C)[0]
    table = file[offset : offset + size]
    assert table[-1] == 0 and size == len(table)
    names, at = [], 0
    while table[at]:
        names.append(table[at + 1 : at + 1 + table[at]])
        at += table[at] + 3
    assert at + 1 == size
    return file, ne, table, names


def write(name, source, kept, after=b"", over=0, past=0, version=None):
    file, ne = bytearray(source[0]), source[1]
    if version:
        struct.pack_into("<H", file, ne + 0x3E, version)
    struct.pack_into("<H", file, ne + 0x20, len(kept) + over)
    struct.pack_into("<I", file, ne + 0x2C, len(file) + past)
    with open(f"{folder}/{name}", "wb") as f:
        f.write(file + kept + after)


def described(length):
    """A description of that length, which comes first in the table."""
    return bytes([length]) + b"D" * length + b"\0\0"


dll = read("nresdll.dll")
table = dll[2]
assert dll[3][-1] == b"NONRES" and b"RESIDENT" not in dll[3], dll[3]
bare = table[:-1]
# JUNK has NONRES's ordinal, so looking it up works wherever the name is
# found. The byte after the cut in the last ordinal isn't 0, so an
# ordinal that takes it is another one, which the module doesn't have.
junk = b"\x04JUNK\x02\x00\x00"
nonres = b"\x06NONRES\x02\x00"

write("WHOLE.DLL", dll, table)
write("BOTH.DLL", dll, bare + junk)
write("ZERO.DLL", dll, bare, b"\0" * 16)
write("JUNK.DLL", dll, bare, junk)
write("ORDINAL.DLL", dll, bare[:-1], b"\x01" + junk)
write("NOORD.DLL", dll, bare[:-2], bare[-2:] + junk)
write("NAME.DLL", dll, bare[:-4], bare[-4:] + junk)
write("FILEEND.DLL", dll, bare)
write("PASTONE.DLL", dll, bare, over=1)
write("WHOLPAST.DLL", dll, table, over=40)
write("PASTEND.DLL", dll, bare, over=40)
write("OFFEND.DLL", dll, bare, past=4096)
# With a second name after NONRES, which is whole in each of them.
write("TWONAME.DLL", dll, bare + junk[:3], junk[3:])
write("TWOORD.DLL", dll, bare + junk[:5], junk[5:])
write("TWOPAST.DLL", dll, bare + junk, over=1)
# Tables of 32 bytes, the size in BIVBX102.DLL. Windows gives memory in
# steps of 32 bytes, so these leave none over after the table.
for name, kept, after in [
    ("DESC32.DLL", described(29), junk),
    ("FULL32.DLL", described(20) + nonres, junk),
    ("ORD32.DLL", (described(21) + nonres)[:-1], b"\x01" + junk),
]:
    assert len(kept) == 32
    write(name, dll, kept, after)

program = read("impord.exe")
write("IMPCUT.EXE", program, program[2][:-1], b"\x04JUNK\x01\x00\x00")
write("IMPPAST.EXE", program, program[2][:-1], over=40)
write("IMPOFF.EXE", program, program[2][:-1], past=4096)

# Marked for Windows 3.10 and for 4.0, whose DllEntryPoint Windows calls.
new = read("nresnew.dll")
assert new[3][-1] == b"DLLENTRYPOINT", new[3]
for letter, version in ("T", 0x30A), ("E", 0x400):
    write(letter + "WHOLE.DLL", new, new[2], version=version)
    write(letter + "NOORD.DLL", new, new[2][:-3], new[2][-3:], version=version)
    write(letter + "PAST.DLL", new, new[2], over=40, version=version)
resident = read("nresres.dll")
write("RESIDENT.DLL", resident, resident[2], version=0x400)
