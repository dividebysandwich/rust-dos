#!/usr/bin/env python3
"""List the pictures of an `intro` run in which the film jumps back.

    python jumps.py RUN-FOLDER

A picture jumps back when one from 0.2 to 2.5 s earlier is closer to it
than the one before it, by more than 0.5 in the mean difference of their
grey pixels at 160 by 120. It needs Pillow.
"""

import pathlib
import sys

from PIL import Image, ImageChops, ImageStat


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    shots = {int(p.stem[1:]): p for p in pathlib.Path(sys.argv[1]).glob("t*.png")}
    times = sorted(shots)
    small = {t: Image.open(shots[t]).convert("L").resize((160, 120)) for t in times}

    def apart(a, b):
        return ImageStat.Stat(ImageChops.difference(small[a], small[b])).mean[0]

    found = 0
    for i in range(2, len(times)):
        now, before = times[i], times[i - 1]
        nearest = min(times[max(0, i - 25) : i - 1], key=lambda t: apart(now, t))
        if apart(now, nearest) + 0.5 < apart(now, before):
            found += 1
            print(
                f"{now} ms: {apart(now, nearest):.2f} from the picture at {nearest} ms, "
                f"{apart(now, before):.2f} from the one at {before} ms"
            )
    print(f"{found} of {len(times)} pictures jump back")


main()
