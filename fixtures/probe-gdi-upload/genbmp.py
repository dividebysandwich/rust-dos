"""genbmp.py: the bitmap files load.rc builds into LOAD16.EXE and
LOAD32.EXE: a 416x158 RLE8 picture of 28 runs a row and a 416x158
8-bit one, with cal.c's colour table, so that LoadBitmap's time can be
set against SetDIBits' and CreateDIBitmap's of the same bits."""
import struct

import model


def table():
    out = bytearray()
    for i in range(256):
        r, g, b = i, i ^ 0x31, 255 - i
        if i == 0:
            r = g = b = 0
        elif i == 1:
            r = g = b = 255
        out += bytes([b, g, r, 0])
    return bytes(out)


def bmp(path, compression, bits):
    info = struct.pack("<IiiHHIIiiII", 40, model.W, model.H, 1, 8, compression,
                       len(bits), 0, 0, 0, 0)
    offset = 14 + len(info) + 1024
    head = struct.pack("<2sIHHI", b"BM", offset + len(bits), 0, 0, offset)
    with open(path, "wb") as f:
        f.write(head + info + table() + bits)


def main():
    rle = model.rle8(model.W, model.H, model.ENCODED, 28, 256)
    bmp("RLE8.BMP", 1, rle)
    rows = bytearray()
    for y in range(model.H):
        rows += bytes((x + y) % 256 for x in range(model.W))
    bmp("RGB8.BMP", 0, bytes(rows))


if __name__ == "__main__":
    main()
