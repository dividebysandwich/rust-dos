"""pe4.py EXE: sets a 32-bit program's operating system and subsystem
versions in its PE header to 4.0, for Windows 98. Nothing else changes."""
import struct
import sys

with open(sys.argv[1], "rb") as f:
    data = bytearray(f.read())
pe = struct.unpack_from("<I", data, 0x3C)[0]
assert data[pe:pe + 4] == b"PE\0\0"
opt = pe + 24
assert struct.unpack_from("<H", data, opt)[0] == 0x10B
assert struct.unpack_from("<I", data, opt + 64)[0] == 0, "it has a checksum"
for at in (opt + 40, opt + 48):  # operating system, subsystem
    print("version", struct.unpack_from("<HH", data, at), "-> (4, 0)")
    struct.pack_into("<HH", data, at, 4, 0)
with open(sys.argv[1], "wb") as f:
    f.write(data)
