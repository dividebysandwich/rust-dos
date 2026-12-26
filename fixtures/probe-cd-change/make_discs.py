"""Write the probe's discs into a folder: a.iso, b.iso, a2.iso, which has
a.iso's volume descriptor and names, and other bytes in its files, and
c.iso, which has a hidden file, an INI file and an empty folder too.

    python make_discs.py FOLDER
"""

import pathlib
import struct
import sys

SECTOR = 2048
SIZE = 2 << 20


def both16(n):
    return struct.pack("<H", n) + struct.pack(">H", n)


def both32(n):
    return struct.pack("<I", n) + struct.pack(">I", n)


def record(name, sector, size, folder, hidden=False):
    when = bytes([98, 6, 1, 12, 0, 0, 0])
    body = (
        both32(sector) + both32(size) + when + bytes([2 * folder + hidden, 0, 0])
        + both16(1) + bytes([len(name)]) + name
    )
    pad = b"" if (len(body) + 2) % 2 == 0 else b"\0"
    return bytes([len(body) + 2 + len(pad), 0]) + body + pad


def contents(tag):
    """Lines of 16 bytes, each with the file's tag and its offset."""
    return b"".join(b"%-7s%07X\r\n" % (tag, at) for at in range(0, SIZE, 16))


def disc(label, files, folder=None):
    sectors = 21
    root = record(b"\0", 20, SECTOR, True) + record(b"\1", 20, SECTOR, True)
    body = b""
    for name, data in sorted(files.items()):
        root += record(name + b";1", sectors, len(data), False, name.startswith(b"HID"))
        body += data.ljust(-len(data) // SECTOR * -SECTOR, b"\0")
        sectors += -(-len(data) // SECTOR)
    if folder:
        inside = record(b"\0", sectors, SECTOR, True) + record(b"\1", 20, SECTOR, True)
        root += record(folder, sectors, SECTOR, True)
        body += inside.ljust(SECTOR, b"\0")
        sectors += 1
    table = bytes([1, 0]) + struct.pack("<I", 20) + struct.pack("<H", 1) + b"\0\0"
    table_be = bytes([1, 0]) + struct.pack(">I", 20) + struct.pack(">H", 1) + b"\0\0"
    stamp = b"1998060112000000" + b"\0"
    pvd = (
        b"\1CD001\1\0" + b" " * 32 + label.ljust(32) + b"\0" * 8 + both32(sectors)
        + b"\0" * 32 + both16(1) + both16(1) + both16(SECTOR) + both32(10)
        + struct.pack("<II", 18, 0) + struct.pack(">II", 19, 0)
        + record(b"\0", 20, SECTOR, True) + b" " * 128 * 4 + b" " * 37 * 3
        + stamp + stamp + (b"0" * 16 + b"\0") * 2 + b"\1\0"
    )
    end = b"\xffCD001\1"
    parts = [b"\0" * SECTOR * 16, pvd, end, table, table_be, root]
    out = parts[0] + b"".join(p.ljust(SECTOR, b"\0") for p in parts[1:])
    return out + body


def main():
    folder = pathlib.Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    a = {b"BOTH.DAT": contents(b"A-BOTH"), b"ONE.DAT": contents(b"A-ONE")}
    b = {b"BOTH.DAT": contents(b"B-BOTH"), b"TWO.DAT": contents(b"B-TWO")}
    a2 = {b"BOTH.DAT": contents(b"Z-BOTH"), b"ONE.DAT": contents(b"Z-ONE")}
    for name, label, files in (("a", b"DISC_A", a), ("b", b"DISC_B", b), ("a2", b"DISC_A", a2)):
        (folder / f"{name}.iso").write_bytes(disc(label, files))
    c = {b"BOTH.DAT": contents(b"C-BOTH"), b"HID.DAT": contents(b"C-HID"), b"ONE.DAT": contents(b"C-ONE")}
    c[b"SET.INI"] = b"[Disc]\r\nName=C\r\n"
    (folder / "c.iso").write_bytes(disc(b"DISC_C", c, b"SUB"))


main()
