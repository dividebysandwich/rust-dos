"""Make d.img, the empty 20 MB FAT16 disk that the probe reads as D:.

usage: python make_disk.py W98SE.IMG d.img

The disk has 40 cylinders of 16 heads and 63 sectors, one active FAT16
partition from sector 63 and a disk signature. Its master boot record's
code is copied from the Windows image (the first argument), and its
volume's OEM name already ends in "IHC", as Windows 95 and 98 write it:
without these, Windows 98 SE wrote to the disk's boot sector as it
started, and the board's BIOS stopped the machine at its boot sector
virus warning.
"""

import struct
import sys

HEADS, SPT, CYLS = 16, 63, 40


def main():
    windows, out = sys.argv[1], sys.argv[2]
    total = HEADS * SPT * CYLS
    img = bytearray(total * 512)
    hidden = SPT
    vol = total - hidden
    spc, rsv, nfat, rootent = 4, 1, 2, 512
    spf = (vol // spc * 2 + 511) // 512 + 1

    bs = bytearray(512)
    bs[0:3] = b"\xEB\x3C\x90"
    bs[3:11] = b")kxJ5IHC"
    struct.pack_into(
        "<HBHBHHBHHHII", bs, 11, 512, spc, rsv, nfat, rootent, vol, 0xF8, spf, SPT, HEADS,
        hidden, 0,
    )
    bs[0x24] = 0x80
    bs[0x26] = 0x29
    bs[0x27:0x2B] = b"\x12\x34\x56\x78"
    bs[0x2B:0x36] = b"PROBEDISK  "
    bs[0x36:0x3E] = b"FAT16   "
    bs[510:512] = b"\x55\xAA"
    base = hidden * 512
    img[base : base + 512] = bs
    for f in range(nfat):
        at = base + (rsv + f * spf) * 512
        img[at : at + 4] = b"\xF8\xFF\xFF\xFF"

    with open(windows, "rb") as f:
        code = f.read(0x1B8)
    mbr = bytearray(512)
    mbr[0:0x1B8] = code
    mbr[0x1B8:0x1BC] = b"\xA1\xB2\xC3\xD4"
    c_end = CYLS - 1
    end_chs = bytes([HEADS - 1, SPT | ((c_end >> 8) << 6), c_end & 0xFF])
    struct.pack_into("<B3sB3sII", mbr, 0x1BE, 0x80, bytes([1, 1, 0]), 0x06, end_chs, hidden, vol)
    mbr[510:512] = b"\x55\xAA"
    img[0:512] = mbr

    with open(out, "wb") as f:
        f.write(img)


if __name__ == "__main__":
    main()
