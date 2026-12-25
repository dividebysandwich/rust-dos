"""Write a 32x32 icon of 16 colours, all black, for nresimp.rc."""

import struct
import sys

image = struct.pack("<IiiHHIIiiII", 40, 32, 64, 1, 4, 0, 0, 0, 0, 0, 0)
image += bytes(16 * 4) + bytes(32 * 16) + bytes(32 * 4)
with open(sys.argv[1], "wb") as f:
    f.write(struct.pack("<HHHBBBBHHII", 0, 1, 1, 32, 32, 16, 0, 1, 4, len(image), 22) + image)
