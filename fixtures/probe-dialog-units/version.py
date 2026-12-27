from pathlib import Path
import struct
import sys
p=Path(sys.argv[1])
b=bytearray(p.read_bytes())
off=struct.unpack_from('<I',b,60)[0]
v=int(sys.argv[2])
if b[off:off+2]==b'NE':
    struct.pack_into('<H',b,off+62,0x030a if v==3 else 0x0400)
else:
    assert b[off:off+2]==b'PE'
    struct.pack_into('<HH',b,off+24+48,v,10 if v==3 else 0)
p.write_bytes(b)
