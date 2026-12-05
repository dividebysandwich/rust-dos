"""Write the movie win98-graph-renderer.c played on Windows 98 SE: a small
uncompressed AVI (24-bit, 64x48, 10 frames at 10 fps) at the path given."""
import struct, sys

W, H, N = 64, 48, 10


def chunk(tag, data):
    pad = b'\0' if len(data) & 1 else b''
    return tag + struct.pack('<I', len(data)) + data + pad


def lst(tag, body):
    return b'LIST' + struct.pack('<I', len(body) + 4) + tag + body


frame_size = W * H * 3
avih = struct.pack('<14I', 100000, frame_size * 10, 0, 0x10, N, 0, 1, frame_size, W, H, 0, 0, 0, 0)
strh = struct.pack('<4s4sIHHIIIIIIIIhhhh', b'vids', b'DIB ', 0, 0, 0, 0, 1, 10, 0, N,
                   frame_size, 0xFFFFFFFF, 0, 0, 0, W, H)
strf = struct.pack('<IiiHHIIiiII', 40, W, H, 1, 24, 0, frame_size, 0, 0, 0, 0)
hdrl = lst(b'hdrl', chunk(b'avih', avih) + lst(b'strl', chunk(b'strh', strh) + chunk(b'strf', strf)))
frames = b''
index = b''
offset = 4
for i in range(N):
    data = bytes([(i * 25) & 0xFF, 0x40, 0x80]) * (W * H)
    c = chunk(b'00db', data)
    index += struct.pack('<4sIII', b'00db', 0x10, offset, len(data))
    offset += len(c)
    frames += c
movi = lst(b'movi', frames)
body = b'AVI ' + hdrl + movi + chunk(b'idx1', index)
open(sys.argv[1], 'wb').write(b'RIFF' + struct.pack('<I', len(body)) + body)
