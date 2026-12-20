"""genres.py: the files res.rc builds into RES16.EXE: 8-bit pictures of
about 1, 4, 10, 16, 32 and 65 KB, made of numbers, RCDATA blobs of 200
to 8,300 bytes (C<size>.BIN, also step.rc's) and the 16-byte blob of RCDATA's table
(T16.BIN)."""
import struct

SIZES = {
    "R1K": (16, 16),
    "R4K": (64, 48),
    "R10K": (96, 96),
    "R16K": (128, 120),
    "R32K": (256, 128),
    "R65K": (416, 158),
}


def bmp(path, w, h):
    bits = bytes((x * 7 + y * 13) & 0xFF for y in range(h) for x in range(w))
    info = struct.pack("<IiiHHIIiiII", 40, w, h, 1, 8, 0, len(bits), 0, 0, 0, 0)
    table = b"".join(bytes([i, i ^ 0x31, 255 - i, 0]) for i in range(256))
    offset = 14 + len(info) + len(table)
    head = struct.pack("<2sIHHI", b"BM", offset + len(bits), 0, 0, offset)
    with open(path, "wb") as f:
        f.write(head + info + table + bits)


BLOBS = (200, 1000, 4000, 4200, 5000, 6000, 7000, 7500, 8100, 8300)


def main():
    for name, (w, h) in SIZES.items():
        bmp(f"{name}.BMP", w, h)
    for size in BLOBS:
        with open(f"C{size}.BIN", "wb") as f:
            f.write(bytes((i * 7) & 0xFF for i in range(size)))
    with open("T16.BIN", "wb") as f:
        f.write(bytes(range(16)))


if __name__ == "__main__":
    main()
