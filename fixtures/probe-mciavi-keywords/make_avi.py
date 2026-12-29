"""Writes T.AVI: 2 frames of 32x24 uncompressed 8-bit pixels at 10 frames a
second, with a palette of 256 colors of its own and an index."""
import struct

W, H, N = 32, 24, 2
STRIDE = (W + 3) & ~3
SIZE = STRIDE * H


def chunk(fourcc, data):
    out = fourcc + struct.pack("<I", len(data)) + data
    return out + (b"\0" if len(data) % 2 else b"")


def riff_list(kind, data):
    return chunk(b"LIST", kind + data)


avih = struct.pack("<IIIIIIIIIIIIII", 100000, SIZE * 10, 0, 0x10, N, 0, 1, SIZE, W, H, 0, 0, 0, 0)
strh = struct.pack("<4s4sIHHIIIIIIIIhhhh", b"vids", b"DIB ", 0, 0, 0, 0, 1, 10, 0, N, SIZE,
                   0xFFFFFFFF, SIZE, 0, 0, W, H)
strf = struct.pack("<IiiHHIIiiII", 40, W, H, 1, 8, 0, SIZE, 0, 0, 256, 0)
strf += b"".join(bytes([k, k * 7 % 256, 255 - k, 0]) for k in range(256))
hdrl = riff_list(b"hdrl", chunk(b"avih", avih)
                 + riff_list(b"strl", chunk(b"strh", strh) + chunk(b"strf", strf)))
frames = [bytes(k % 256 for k in range(SIZE)), bytes((k + 128) % 256 for k in range(SIZE))]
movi = riff_list(b"movi", b"".join(chunk(b"00db", f.ljust(SIZE, b"\0")) for f in frames))
index = b""
offset = 4
for f in frames:
    index += struct.pack("<4sIII", b"00db", 0x10, offset, SIZE)
    offset += 8 + SIZE
body = b"AVI " + hdrl + movi + chunk(b"idx1", index)
with open("T.AVI", "wb") as out:
    out.write(b"RIFF" + struct.pack("<I", len(body)) + body)
