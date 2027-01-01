#!/usr/bin/env python3
"""Compare rust-dos's pictures of the probe's cases with Windows 98 SE's.

    python pixels.py WORK [LINES]

WORK is the folder that guest_probe.py kept of a run on both machines. Each
machine has in C:\\X\\PICTURES.RAW each picture that its first codec gave, once,
in the order they first appeared, and the logs say after which packet that
was. For each case this prints how many new pictures it has, and the mean
and the largest difference of a colour over them. With LINES, it prints a
line for each picture. The two machines' pictures have to appear after the
same packets, which order.py checks too. It needs NumPy.
"""

import pathlib
import sys

import numpy

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2] / "tools"))
import fat_image  # noqa: E402
import order  # noqa: E402


def firsts(log):
    """(case, packet, type) of each picture that the log's first codec
    gave, as they first appeared."""
    seen, out = {None}, []
    for name, calls in next(iter(order.load(log).values())).items():
        for packet, kind, _, crc in calls:
            if crc not in seen:
                seen.add(crc)
                out.append((name, packet, kind))
    return out


def channels(data, bits):
    """A picture's colours, those of 16 bits a pixel (5 each) as 0 to 31."""
    if bits == 24:
        return numpy.frombuffer(data, numpy.uint8).astype(int)
    words = numpy.frombuffer(data, numpy.uint16).astype(int)
    return numpy.stack([words >> 10 & 31, words >> 5 & 31, words & 31])


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    work = pathlib.Path(sys.argv[1])
    ours_log = work / "rust-dos/drive/X/IV41ORD.TXT"
    ours = (work / "rust-dos/drive/X/PICTURES.RAW").read_bytes()
    with fat_image.Volume(work / "disk.img") as volume:
        real = volume.read_file("X/PICTURES.RAW")
        (work / "real.txt").write_bytes(volume.read_file("X/IV41ORD.TXT"))
    pictures = firsts(work / "real.txt")
    if pictures != firsts(ours_log):
        sys.exit("the pictures appear after other packets: run order.py")
    at, cases = 0, {}
    for name, packet, kind in pictures:
        # Civilization II's film is 320 by 240 too.
        bits = 16 if "16 bits" in name else 24
        size = 320 * 240 * bits // 8
        a, b = (channels(d[at : at + size], bits) for d in (real, ours))
        at += size
        apart = abs(a - b)
        cases.setdefault((name, kind), []).append((apart.mean(), apart.max()))
        if len(sys.argv) == 3:
            print(f"{name}: {packet} type {kind} mean {apart.mean():.2f} most {apart.max()}")
    if at != len(real) or at != len(ours):
        sys.exit("the files don't have the logs' pictures")
    for (name, kind), values in cases.items():
        means, most = zip(*values)
        print(
            f"{name}: {len(values)} new pictures of type {kind}, "
            f"mean {sum(means) / len(means):.2f}, most {max(most)}"
        )


if __name__ == "__main__":
    main()
