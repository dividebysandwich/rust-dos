"""Make RESLONG.EXE, whose resource table gives resource 1 a length 58
bytes past the end of the file, as Mordor's UNWIP.EXE does for its
last resource, and RESCUT.EXE, cut 100 bytes into the resource's 1000,
from the EXE given, whose last data must be that resource. Prints the
resource table's entry."""
import struct
import sys

d = bytearray(open(sys.argv[1], 'rb').read())
ne = struct.unpack_from('<I', d, 0x3C)[0]
rt = ne + struct.unpack_from('<H', d, ne + 0x24)[0]
shift = struct.unpack_from('<H', d, rt)[0]
p = rt + 2
found = None
while True:
    t, n = struct.unpack_from('<HH', d, p)
    if t == 0:
        break
    p += 8
    for _ in range(n):
        off, ln, _, rid = struct.unpack_from('<HHHH', d, p)
        if t == 0x800A and rid == 0x8001:
            found = (p, off << shift, ln << shift)
        p += 12
entry, start, length = found
print(f'file {len(d)}, resource at {start}, table length {length}, shift {shift}')
if start + length != len(d):
    sys.exit('the resource is not last in the file')
if 58 % (1 << shift):
    sys.exit(f'58 bytes are not a whole number of {1 << shift}-byte units')
long = bytearray(d)
struct.pack_into('<H', long, entry + 2, (length + 58) >> shift)
open('RESLONG.EXE', 'wb').write(long)
open('RESCUT.EXE', 'wb').write(d[:start + 900])
