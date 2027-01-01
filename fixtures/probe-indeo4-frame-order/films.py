#!/usr/bin/env python3
"""Write the packet files that IV41ORD.EXE reads from a game's films.

    python films.py AVI-FOLDER OUT-FOLDER

AVI-FOLDER is GAME/AVI of Age of Empires' CD. OUT-FOLDER, which has to be
outside the repository, gets INTRO.PKT, LOGO1.PKT, LOGO2.PKT, BAB1.PKT and
MIX.PKT: the video packets from the start of each film, and some of them
cut, damaged or relabelled. They hold the game's films, so they are never
committed.
"""

import pathlib
import struct
import sys

COUNTS = {"INTRO": 105, "LOGO1": 60, "LOGO2": 60, "BAB1": 60}


def kind(data):
    """A frame's type, 3 bits after the start code of 18."""
    return data[2] >> 2 & 7


def packets(avi, count):
    """The size of an AVI file's picture, and its first `count` video
    packets as (key frame flag, data), by its idx1 index."""
    index = avi.rfind(b"idx1")
    size = struct.unpack_from("<I", avi, index + 4)[0]
    entries = list(struct.iter_unpack("<4sIII", avi[index + 8 : index + 8 + size]))
    entries = [e for e in entries if e[0][2:] in (b"dc", b"db")][:count]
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
    out = size + struct.pack("<I", len(frames))
    for key, data in frames:
        out += struct.pack("<II", len(data), key) + data + bytes(-len(data) & 3)
    path.write_bytes(out)


def mix(intro, logo):
    """INTRO's packets 45 to 59 as 0 to 14, then the four that iv41ord.c
    describes at its SEQ lines of MIX."""
    group = intro[45:60]
    key = group[0][1]
    relabelled = bytearray(key)
    relabelled[2] = relabelled[2] & ~0x1C | 1 << 2
    # The inter frame in the key frame's packet: a start code, the type 2
    # and a header that gives its size.
    inner = key.find(b"\xf8\xff\x8b", 100)
    if kind(key) != 0 or inner < 0 or key.find(b"\xf8\xff\x8b", inner + 1) >= 0:
        sys.exit("packet 45 of INTRO.AVI isn't the key frame expected")
    repeat = next(f for f in logo if f[1] and kind(f[1]) == 5)
    inter = group[3][1]
    damaged = inter[:2000] + b"\xff" * (len(inter) - 2000)
    return group + [repeat, (0, bytes(relabelled)), (1, key[:inner]), (0, damaged)]


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    source, out = map(pathlib.Path, sys.argv[1:])
    films = {}
    for name, count in COUNTS.items():
        size, films[name] = packets((source / f"{name}.AVI").read_bytes(), count)
        write(out / f"{name}.PKT", size, films[name])
    write(out / "MIX.PKT", size, mix(films["INTRO"], films["LOGO1"]))


main()
