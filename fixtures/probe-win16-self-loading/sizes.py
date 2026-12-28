"""Copy an NE file with other sizes in its header, in hex:

    python sizes.py FROM TO [DATA=EF10] [HEAP=400] [STACK=800] [SP=100]

DATA is the minimum allocation of the automatic data segment.
"""

import struct
import sys

WORDS = {"HEAP": 0x10, "STACK": 0x12, "SP": 0x18}

file = bytearray(open(sys.argv[1], "rb").read())
ne = struct.unpack_from("<I", file, 0x3C)[0]
dgroup = struct.unpack_from("<H", file, ne + 0x0E)[0]
segments = ne + struct.unpack_from("<H", file, ne + 0x22)[0]
for word in sys.argv[3:]:
    name, value = word.split("=")
    at = segments + 8 * (dgroup - 1) + 6 if name == "DATA" else ne + WORDS[name]
    struct.pack_into("<H", file, at, int(value, 16))
open(sys.argv[2], "wb").write(file)
