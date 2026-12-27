"""Write rle.bmp: a 16x4 RLE8 bitmap with biSizeImage 0, for rlesz.rc;
and with a second argument, rle16.bmp there: the same with biSizeImage
16, the codes' size.

Each row is a run of 16 pixels of its index (1 to 4) and the end of the
line; the last row ends with the end-of-bitmap code instead. Its colors
are grays, index i at 30h times i. The codes take 16 bytes where the
plain rows would take 64.
"""

import struct
import sys

codes = bytes([16, 1, 0, 0, 16, 2, 0, 0, 16, 3, 0, 0, 16, 4, 0, 1])
colors = b"".join(bytes([i * 0x30 & 0xFF] * 3 + [0]) for i in range(256))
header = struct.pack("<IiiHHIIiiII", 40, 16, 4, 1, 8, 1, 0, 0, 0, 0, 0)
header16 = struct.pack("<IiiHHIIiiII", 40, 16, 4, 1, 8, 1, 16, 0, 0, 0, 0)
offset = 14 + len(header) + len(colors)
size = offset + len(codes)
file = struct.pack("<2sIHHI", b"BM", size, 0, 0, offset)
with open(sys.argv[1] if len(sys.argv) > 1 else "rle.bmp", "wb") as f:
    f.write(file + header + colors + codes)
if len(sys.argv) > 2:
    with open(sys.argv[2], "wb") as f:
        f.write(file + header16 + colors + codes)
