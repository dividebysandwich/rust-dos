"""Write the original synthetic GPWPROBE.AVI for win98-avifile-cram.c."""
import struct
from pathlib import Path
import sys

def chunk(tag, data):
    return tag + struct.pack('<I', len(data)) + data + b'\0' * (len(data) & 1)

def ls(tag, data):
    return chunk(b'LIST', tag + data)

w, h = 8, 4
frame = struct.pack('<HHH', 0xFC00, 0x83E0, 0)
head = struct.pack('<14I', 100000, 0, 0, 0x10, 1, 0, 1, len(frame),
                   w, h, 0, 0, 0, 0)
strh = struct.pack('<4s4sIHHIIIIIIIIhhhh', b'vids', b'MSVC', 0, 0, 0, 0,
                   1, 10, 0, 1, len(frame), 0xFFFFFFFF, 0, 0, 0, w, h)
strf = struct.pack('<IiiHH4sIiiII', 40, w, h, 1, 16, b'CRAM',
                   w * h * 2, 0, 0, 0, 0)
header = ls(b'hdrl', chunk(b'avih', head) +
            ls(b'strl', chunk(b'strh', strh) + chunk(b'strf', strf)))
movi = ls(b'movi', chunk(b'00dc', frame))
idx = chunk(b'idx1', struct.pack('<4sIII', b'00dc', 0x10, 4, len(frame)))
Path(sys.argv[1]).write_bytes(chunk(b'RIFF', b'AVI ' + header + movi + idx))
