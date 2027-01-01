#!/usr/bin/env python3
"""Compare rust-dos's pictures of a film with Windows 98 SE's.

    python pixels.py WORK

WORK is the folder that guest_probe.py kept of a run on both machines.
Each has the pictures of INTRO's packets 75 to 104 in C:\\X\\FRAMES.RAW, 24
bits a pixel. For each packet this prints the frame's type in INTRO's
group, and the mean and the largest difference of a colour. `as` is the
packet whose picture on Windows is the closest. It needs NumPy.
"""

import pathlib
import sys

import numpy

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2] / "tools"))
import fat_image  # noqa: E402

TYPES = (0, 3, 3, 2, 3, 3, 2, 3, 3, 2, 3, 3, 6, 4, 4)


def pictures(data):
    return numpy.frombuffer(data, numpy.uint8).reshape(len(TYPES) * 2, -1).astype(int)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    work = pathlib.Path(sys.argv[1])
    with fat_image.Volume(work / "disk.img") as volume:
        real = pictures(volume.read_file("X/FRAMES.RAW"))
    ours = pictures((work / "rust-dos/drive/X/FRAMES.RAW").read_bytes())
    for i, picture in enumerate(ours):
        apart = [abs(picture - r) for r in real]
        nearest = min(range(len(real)), key=lambda j: apart[j].mean())
        print(
            f"{75 + i} type {TYPES[i % len(TYPES)]} mean {apart[i].mean():.2f} "
            f"most {apart[i].max()} as {75 + nearest}"
        )


main()
