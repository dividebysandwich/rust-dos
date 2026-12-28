"""Mark a 16-bit Windows program for Windows 4.0: python mark40.py FILE"""
import struct
import sys

with open(sys.argv[1], "r+b") as f:
    f.seek(0x3C)
    header = struct.unpack("<I", f.read(4))[0]
    f.seek(header)
    if f.read(2) != b"NE":
        sys.exit("not a 16-bit Windows program")
    f.seek(header + 0x3E)
    f.write(b"\x00\x04")
