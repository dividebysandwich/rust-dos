"""Sets a PE file's OS and subsystem versions to 4.0, which Windows 98
needs (the MSVC 2019 linker writes 6.0), and prints the old ones."""
import struct
import sys

path = sys.argv[1]
b = bytearray(open(path, "rb").read())
pe = struct.unpack_from("<I", b, 0x3C)[0]
opt = pe + 24
print("os %d.%d subsystem %d.%d" % struct.unpack_from("<HHxxxxHH", b, opt + 40))
struct.pack_into("<HH", b, opt + 40, 4, 0)
struct.pack_into("<HH", b, opt + 48, 4, 0)
open(path, "wb").write(b)
