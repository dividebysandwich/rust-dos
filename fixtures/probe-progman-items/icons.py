"""Make two solid 32 by 32 icons for the group probe in its build folder."""

import struct
from pathlib import Path


def icon(name, color):
    # Four bits per pixel, palette entry 1 fills the image, no mask.
    bitmap = struct.pack("<IiiHH6I", 40, 32, 64, 1, 4, 0, 0, 0, 0, 0, 0)
    bitmap += struct.pack("<16I", 0, color, *([0] * 14))
    bitmap += bytes([0x11]) * 512 + bytes(128)
    entry = struct.pack("<4BHHII", 32, 32, 16, 0, 1, 4, len(bitmap), 22)
    Path(name).write_bytes(struct.pack("<HHH", 0, 1, 1) + entry + bitmap)


icon("red.ico", 0xFF0000)
icon("green.ico", 0x00FF00)
Path("group.rc").write_text('1 ICON "red.ico"\n2 ICON "green.ico"\n')
