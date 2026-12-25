"""Writes T.AVI: 4 frames of 32x24 in the FourCC PRB1 at 10 frames a
second, each 16 bytes of one value (20h, 60h, A0h, E0h), key frames but
for the second and the fourth, with an index."""
import struct

W, H, SIZE = 32, 24, 16
FRAMES = [(0x20, True), (0x60, False), (0xA0, True), (0xE0, False)]


def chunk(fourcc, data):
    out = fourcc + struct.pack("<I", len(data)) + data
    return out + (b"\0" if len(data) % 2 else b"")


def riff_list(kind, data):
    return chunk(b"LIST", kind + data)


N = len(FRAMES)
avih = struct.pack("<14I", 100000, SIZE * 10, 0, 0x10, N, 0, 1, SIZE, W, H, 0, 0, 0, 0)
strh = struct.pack("<4s4sIHHIIIIIIIIhhhh", b"vids", b"PRB1", 0, 0, 0, 0, 1, 10, 0, N, SIZE,
                   0xFFFFFFFF, 0, 0, 0, W, H)
strf = struct.pack("<IiiHH4sIiiII", 40, W, H, 1, 24, b"PRB1", W * H * 3, 0, 0, 0, 0)
hdrl = riff_list(b"hdrl", chunk(b"avih", avih)
                 + riff_list(b"strl", chunk(b"strh", strh) + chunk(b"strf", strf)))
movi = riff_list(b"movi", b"".join(chunk(b"00dc", bytes([v]) * SIZE) for v, _ in FRAMES))
index = b"".join(struct.pack("<4sIII", b"00dc", 0x10 if key else 0, 4 + n * (8 + SIZE), SIZE)
                 for n, (_, key) in enumerate(FRAMES))
body = b"AVI " + hdrl + movi + chunk(b"idx1", index)
with open("T.AVI", "wb") as out:
    out.write(b"RIFF" + struct.pack("<I", len(body)) + body)
