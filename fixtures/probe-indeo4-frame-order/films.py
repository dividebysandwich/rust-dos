#!/usr/bin/env python3
"""Write the packet files that IV41ORD.EXE reads from two games' films.

    python films.py AOE-FOLDER CIV-FOLDER OUT-FOLDER

AOE-FOLDER is GAME/AVI of Age of Empires Gold Edition's CD, and CIV-FOLDER
is CIV2/VIDEO of Civilization II: Multiplayer Gold Edition's. OUT-FOLDER,
which has to be outside the repository, gets a .PKT file for each film
with its first video packets, and MIX.PKT: a group of INTRO's packets and
some of them cut, damaged, relabelled or made here (`mix`). They hold the
games' films, so they are never committed.
"""

import pathlib
import struct
import sys


class Bits:
    """Bits from the low bit of each byte up, as Indeo's are packed."""

    def __init__(self, data=b""):
        self.bits = [b >> i & 1 for b in data for i in range(8)]
        self.at = 0

    def read(self, n):
        value = sum(b << i for i, b in enumerate(self.bits[self.at : self.at + n]))
        self.at += n
        return value

    def put(self, n, value):
        self.bits += [value >> i & 1 for i in range(n)]

    def align(self):
        self.bits += [0] * (-len(self.bits) % 8)

    def bytes(self):
        self.align()
        b = self.bits
        return bytes(sum(b[i + k] << k for k in range(8)) for i in range(0, len(b), 8))


def kind(data):
    """A frame's type, 3 bits after the start code of 18."""
    return data[2] >> 2 & 7


def header(data):
    """Of a frame that isn't a null frame: the bit where the flag of the
    3-bit field is, the field or None, and the bit where the header ends,
    before its padding to a byte."""
    b = Bits(data[:80])

    def huffman():
        if b.read(1) and b.read(3) == 7:
            b.read(4 * b.read(4))

    b.read(23)
    if b.read(1):
        b.read(24)  # the frame's size
    if b.read(1):
        b.read(32)
    if b.read(3) == 7:
        b.read(32)
    if b.read(1):
        b.read(8)
    b.read(2)
    if b.read(2) == 2:
        b.read(8)
    b.read(2)
    if b.read(1):
        b.read(20)
    if b.read(1):
        b.read(8)
    huffman()
    huffman()
    if b.read(1):
        b.read(3)
    b.read(7)
    at = b.at
    field = b.read(3) if b.read(1) else None
    if b.read(1):
        b.read(16)
    while b.read(1):
        b.read(8)
    b.read(1)
    return at, field, b.at


def with_field(data, value):
    """The frame `data` with the field set to `value`, or without it."""
    at, _, end = header(data)
    had = Bits(data[at // 8 : at // 8 + 1]).bits[at % 8]
    b = Bits(data[: end // 8 + 1])
    rest = b.bits[at + 1 + 3 * had : end]
    b.bits = b.bits[:at]
    b.put(1, value is not None)
    b.put(3 if value is not None else 0, value or 0)
    b.bits += rest
    return sized(b.bytes() + data[(end + 7) // 8 :], len(data) - size_of(data))


def size_of(data):
    return int.from_bytes(data[3:6], "little")


def sized(data, after=0):
    """The frame `data` with its header's size set, `after` bytes less."""
    return data[:3] + (len(data) - after).to_bytes(3, "little") + data[6:]


def empty_bands(b, bands):
    """Adds `bands`, each (plane, number), whose tiles are all empty."""
    for plane, number in bands:
        b.align()
        b.put(2, plane)
        b.put(4, number)
        b.put(5, 0)
        b.put(2, 1 if plane == 0 else 2)  # macroblocks of 8, or of 4
        b.put(2, 0)
        b.put(5, 7)
        b.put(1, 0)
        b.put(5, 0 if plane == 0 else 10)
        b.put(4, 0 if plane == 0 else 5)
        b.put(5, 0)
        b.put(3, 0)
        b.align()
        b.put(6, 63)
        b.align()


def emptied(data, bands, at=None):
    """The frame `data`, in which `bands`, the last ones, are empty. They
    start at the byte `at`, or after the header."""
    b = Bits(data[: at or 80])
    if at is None:
        b.bits = b.bits[: header(data)[2]]
    elif data[at] & 63 != bands[0][0] | bands[0][1] << 2:
        sys.exit("the key frame isn't the one expected")
    empty_bands(b, bands)
    # The version string and its padding are the last 24 bytes.
    return sized(b.bytes() + data[-24:])


ALL = [(0, 0), (0, 1), (0, 2), (0, 3), (1, 0), (2, 0)]


def packets(avi, count):
    """The size of an AVI file's picture, and its first `count` video
    packets as (key frame flag, data), by its idx1 index."""
    index = avi.rfind(b"idx1")
    size = struct.unpack_from("<I", avi, index + 4)[0]
    entries = list(struct.iter_unpack("<4sIII", avi[index + 8 : index + 8 + size]))
    entries = [e for e in entries if e[0][:2] == b"00"][:count]
    # The offsets count from the file's start or from the list's name.
    movi = avi.find(b"movi")
    first = entries[0]
    base = movi if avi[movi + first[2] :][:4] == first[0] else 0
    format_ = avi.find(b"strf")
    return avi[format_ + 12 : format_ + 20], [
        (flags >> 4 & 1, avi[base + at + 8 : base + at + 8 + length])
        for _, flags, at, length in entries
    ]


def write(path, size, frames):
    """Each packet has its length, its key frame flag, and the header's
    field or 9 without one."""
    out = size + struct.pack("<I", len(frames))
    for key, data in frames:
        field = header(data)[1] if len(data) > 20 and kind(data) < 5 else None
        out += struct.pack("<III", len(data), key, 9 if field is None else field)
        out += data + bytes(-len(data) & 3)
    path.write_bytes(out)


def damaged(data, at):
    return data[:at] + b"\xff" * (len(data) - at)


def relabelled(data, first, bits, value):
    b = Bits(data)
    b.bits[first : first + bits] = [value >> i & 1 for i in range(bits)]
    return b.bytes()


def mix(intro, logo):
    """INTRO's packets 45 to 59 as 0 to 14, then those that iv41ord.c
    lists."""
    group = intro[45:60]
    data = [d for _, d in group]
    key, inter = data[0], data[3]
    inner = size_of(key)
    if kind(key) != 0 or kind(key[inner:]) != 2:
        sys.exit("packet 45 of INTRO.AVI isn't the key frame expected")
    repeat = next(d for _, d in logo if d and kind(d) == 5)
    return group + [
        (0, repeat),  # 15
        (0, relabelled(key, 18, 3, 1)),
        (1, key[:inner]),
        (0, damaged(inter, 2000)),
        (0, with_field(inter, 0)),  # 19
        (0, with_field(inter, 1)),
        (0, with_field(inter, None)),
        (1, damaged(key, 2000)),  # 22
        (1, b"\0" + key[1:]),
        (1, damaged(key, inner + 500)),
        (0, damaged(data[4], 2000)),  # 25
        (0, damaged(data[13], 2000)),
        (1, emptied(key[:inner], ALL)),  # 27
        (0, relabelled(inter, 49, 3, 2)),
        (1, damaged(key[:inner], inner - 24)),
        (0, emptied(data[1], ALL)),  # 30
        (1, emptied(key[:inner], ALL[5:], 24082)),
    ]


def main():
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    aoe, civ, out = map(pathlib.Path, sys.argv[1:])
    films = {}
    for folder, name, count in [
        (aoe, "INTRO", 105),
        (aoe, "LOGO1", 60),
        (aoe, "LOGO2", 60),
        (aoe, "BAB1", 60),
        (civ, "WONDER00", 60),
    ]:
        size, films[name] = packets((folder / f"{name}.AVI").read_bytes(), count)
        if name == "LOGO1":
            # 60: an inter frame with the field of INTRO's.
            films[name].append((0, with_field(films[name][8][1], 2)))
        if name == "INTRO":
            group = size
        write(out / f"{name}.PKT", size, films[name])
    write(out / "MIX.PKT", group, mix(films["INTRO"], films["LOGO1"]))


if __name__ == "__main__":
    main()
