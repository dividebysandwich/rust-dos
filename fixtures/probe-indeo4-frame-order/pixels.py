#!/usr/bin/env python3
"""Compare rust-dos's pictures of the probe's cases with Windows 98 SE's.

    python pixels.py WORK [LINES]

WORK is the folder that guest_probe.py kept of a run on both machines. Each
machine has in C:\\X\\PICTURES.RAW each picture that its first codec gave, once,
in the order they first appeared. For each new picture of Windows' codec,
this takes rust-dos's after the same packet of the same case. For each case
and frame type it prints how many there are, the mean difference of a
colour over them and the largest. With LINES, it prints a line for each
picture. It needs NumPy.
"""

import pathlib
import sys

import numpy

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2] / "tools"))
import fat_image  # noqa: E402
import order  # noqa: E402

SIZE = 320 * 240  # every film's


def pictures(log, data):
    """The first codec's calls in a log: [((case, place, packet, type), the
    picture's bytes or None, whether the picture is new)]. An output that the
    codec left alone is in the file too, once of each size."""
    seen, at, out = {}, 0, []
    for name, calls in next(iter(order.load(log).values())).items():
        size = SIZE * (2 if "16 bits" in name else 3)
        for place, (packet, kind, _, crc) in enumerate(calls):
            new = (crc, size) not in seen
            if new:
                seen[crc, size] = data[at : at + size]
                at += size
            picture = seen[crc, size] if crc else None
            out.append(((name, place, packet, kind), picture, new and bool(crc)))
    if at != len(data):
        sys.exit(f"{log} isn't the log of its pictures")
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
    ours = {call: picture for call, picture, _ in pictures(ours_log, ours)}
    cases = {}
    for call, picture, new in pictures(work / "real.txt", real):
        if not new:
            continue
        name, _, packet, kind = call
        if ours[call] is None:
            print(f"{name}: {packet} type {kind}: rust-dos has no picture")
            continue
        bits = 16 if "16 bits" in name else 24
        apart = abs(channels(picture, bits) - channels(ours[call], bits))
        cases.setdefault((name, kind), []).append((apart.mean(), apart.max()))
        if len(sys.argv) == 3:
            print(f"{name}: {packet} type {kind} mean {apart.mean():.2f} most {apart.max()}")
    for (name, kind), values in cases.items():
        means, most = zip(*values)
        print(
            f"{name}: {len(values)} new pictures of type {kind}, "
            f"mean {sum(means) / len(means):.2f}, most {max(most)}"
        )


if __name__ == "__main__":
    main()
