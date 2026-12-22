"""Write a film for dsfull.c: 20 uncompressed frames at 10 fps, of
320x240 for TEST.AVI. build.cmd has the sizes of the others.

    python mkavi.py OUT.AVI [LINES [WIDTH]]

The width is a multiple of 4.
"""

import struct
import sys

FRAMES, FPS = 20, 10
W = int(sys.argv[3]) if len(sys.argv) > 3 else 320
H = int(sys.argv[2]) if len(sys.argv) > 2 else 240


def chunk(tag, data):
    pad = b"\0" if len(data) & 1 else b""
    return tag + struct.pack("<I", len(data)) + data + pad


def lst(kind, body):
    return chunk(b"LIST", kind + body)


def main():
    stride = W * 3
    size = stride * H
    frames = []
    for i in range(FRAMES):
        shade = (i * 12) & 0xFF
        frames.append(bytes([shade, 0x40, 0xFF - shade]) * (W * H))

    avih = struct.pack(
        "<14I",
        1000000 // FPS, size * FPS, 0, 0x10, FRAMES, 0, 1, size, W, H, 0, 0, 0, 0
    )
    strh = struct.pack(
        "<4s4sIHHIIIIIIIIhhhh",
        b"vids", b"DIB ", 0, 0, 0, 0, 1, FPS, 0, FRAMES, size, 0xFFFFFFFF, 0,
        0, 0, W, H,
    )
    strf = struct.pack("<IiiHHIIiiII", 40, W, H, 1, 24, 0, size, 0, 0, 0, 0)
    hdrl = lst(
        b"hdrl", chunk(b"avih", avih) + lst(b"strl", chunk(b"strh", strh) + chunk(b"strf", strf))
    )
    movi_body = b"".join(chunk(b"00db", f) for f in frames)
    movi = lst(b"movi", movi_body)
    index = b""
    offset = 4
    for f in frames:
        index += struct.pack("<4sIII", b"00db", 0x10, offset, len(f))
        offset += 8 + len(f)
    body = b"AVI " + hdrl + movi + chunk(b"idx1", index)
    with open(sys.argv[1], "wb") as out:
        out.write(b"RIFF" + struct.pack("<I", len(body)) + body)


main()
