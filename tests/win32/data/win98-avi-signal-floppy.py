"""Build a read-only 1.44 MB floppy with an authored Win32 MCI probe and AVI."""
from pathlib import Path
import struct
import sys

def avi():
    def chunk(tag, data): return tag+struct.pack('<I', len(data))+data+(b'\0' if len(data) % 2 else b'')
    def pack_into(buf, off, *items): struct.pack_into('<'+'I'*len(items), buf, off, *items)
    frame_size=4*3*4
    main=bytearray(56)
    pack_into(main,0,200000,frame_size*5,0,0x10,4,0,1,frame_size,4,4)
    header=bytearray(56); header[:8]=b'vidsDIB '
    pack_into(header,20,1,5,0,4,frame_size,0xffffffff,0)
    struct.pack_into('<4h',header,48,0,0,4,4)
    fmt=struct.pack('<3I2H6I',40,4,4,1,24,0,frame_size,0,0,0,0)
    hdrl=chunk(b'LIST', b'hdrl'+chunk(b'avih', main)+chunk(b'LIST', b'strl'+chunk(b'strh',header)+chunk(b'strf',fmt)))
    movi=bytearray(b'movi'); idx=bytearray()
    for bgr in (b'\0\0\xff',b'\0\xff\0',b'\xff\0\0',b'\xff\xff\xff'):
        idx+=struct.pack('<4sIII',b'00db',0x10,len(movi),frame_size)
        movi+=chunk(b'00db',bgr*16)
    return chunk(b'RIFF', b'AVI '+hdrl+chunk(b'LIST',movi)+chunk(b'idx1',idx))
def floppy(files):
    out=bytearray(1474560); out[:11]=b'\xeb\x3c\x90RUSTDOS '
    struct.pack_into('<HBHBHHBHHHII',out,11,512,1,1,2,224,2880,0xf0,9,18,2,0,0)
    struct.pack_into('<BBBI11s8s',out,36,0,0,0x29,42,b'AVIPROBE   ',b'FAT12   ')
    out[510:512]=b'\x55\xaa'
    fat=bytearray(9*512); fat[:3]=b'\xf0\xff\xff'
    def mark(n,v):
        off=n+n//2
        old=int.from_bytes(fat[off:off+2],'little')
        val=((old & 0x000f) | (v<<4)) if n%2 else ((old & 0xf000) | v)
        fat[off:off+2]=val.to_bytes(2,'little')
    cluster=2
    for i,(name,data) in enumerate(files):
        first=cluster; assert len(name)==11
        for off in range(0,len(data),512):
            at=(33+cluster-2)*512
            block=data[off:off+512]
            out[at:at+len(block)]=block
            mark(cluster,cluster+1 if off+512<len(data) else 0xfff)
            cluster+=1
        ent=19*512+i*32
        struct.pack_into('<11sB14xHI',out,ent,name,0x20,first,len(data))
    out[512:512+len(fat)]=fat
    out[512+len(fat):512+2*len(fat)]=fat
    return out
Path(sys.argv[2]).write_bytes(floppy([(b'PROBE   EXE',Path(sys.argv[1]).read_bytes()),(b'SIG     AVI',avi())]))
