# mark.py IN OUT MAJOR MINOR: the Windows version an NE or a PE program is marked for
import sys,struct
d=bytearray(open(sys.argv[1],'rb').read()); h=struct.unpack_from('<I',d,60)[0]; M,m=int(sys.argv[3]),int(sys.argv[4])
if d[h:h+2]==b'NE': d[h+0x3E]=m; d[h+0x3F]=M
else: struct.pack_into('<HH',d,h+24+48,M,m)
open(sys.argv[2],'wb').write(d)
