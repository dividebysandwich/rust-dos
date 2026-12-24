"""Write joliet.iso, a disc whose primary and Joliet descriptors have
different labels and so different sums.

    python make_joliet.py FOLDER
"""

import pathlib
import struct
import sys

SECTOR = 2048


def both16(n):
    return struct.pack("<H", n) + struct.pack(">H", n)


def both32(n):
    return struct.pack("<I", n) + struct.pack(">I", n)


def record(name, sector, size, folder):
    when = bytes([98, 6, 1, 12, 0, 0, 0])
    body = (
        both32(sector) + both32(size) + when + bytes([2 if folder else 0, 0, 0])
        + both16(1) + bytes([len(name)]) + name
    )
    pad = b"" if len(body) % 2 == 0 else b"\0"
    return bytes([len(body) + 2 + len(pad), 0]) + body + pad


def wide(text):
    return text.encode("utf-16-be")


def disc():
    data = b"joliet\r\n" * 256
    folder = lambda at: record(b"\0", at, SECTOR, True) + record(b"\1", at, SECTOR, True)
    stamp = b"1998060112000000" + b"\0"

    def descriptor(kind, label, escape, tables, root):
        return (
            bytes([kind]) + b"CD001\1\0" + b" " * 32 + label + b"\0" * 8
            + both32(26) + escape.ljust(32, b"\0") + both16(1) + both16(1) + both16(SECTOR)
            + both32(10) + struct.pack("<II", tables, 0) + struct.pack(">II", tables + 1, 0)
            + record(b"\0", root, SECTOR, True) + b" " * 128 * 4 + b" " * 37 * 3
            + stamp + stamp + (b"0" * 16 + b"\0") * 2 + b"\1\0"
        )

    def tables(root):
        return [bytes([1, 0]) + struct.pack(order + "IH", root, 1) + b"\0\0" for order in "<>"]

    parts = [
        descriptor(1, b"PLAIN".ljust(32), b"", 19, 23),
        descriptor(2, wide("JolietLabel".ljust(16)), b"%/E", 21, 24),
        b"\xffCD001\1",
        *tables(23),
        *tables(24),
        folder(23) + record(b"ONE.TXT;1", 25, len(data), False),
        folder(24) + record(wide("One long name.txt;1"), 25, len(data), False),
        data,
    ]
    return b"\0" * SECTOR * 16 + b"".join(p.ljust(SECTOR, b"\0") for p in parts)


if __name__ == "__main__":
    (pathlib.Path(sys.argv[1]) / "joliet.iso").write_bytes(disc())
