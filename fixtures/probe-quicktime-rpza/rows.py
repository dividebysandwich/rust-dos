#!/usr/bin/env python3
"""rows.py BLOCK...: where a copy of QuickTime's film block has bars

BLOCK is a B<n>.BIN of qtfilm.c: 100 rows of 320 pixels of 2 bytes in each
64 KB, for a film of 320x240. For each multiple of 4 it counts the columns
in which the row differs from the one above it: a bar's edges, at its first
row and 4 rows later, stand out among the blocks' edges.
"""

import struct
import sys

for name in sys.argv[1:]:
    data = open(name, "rb").read()
    rows = [
        struct.unpack_from("<320H", data, y // 100 * 0x10000 + y % 100 * 640)
        for y in range(240)
    ]
    edges = {
        y: sum(
            max(abs((a >> s & 31) - (b >> s & 31)) for s in (0, 6, 11)) > 5
            for a, b in zip(rows[y], rows[y - 1])
        )
        for y in range(4, 240, 4)
    }
    most = sorted(edges, key=lambda y: -edges[y])[:6]
    print(name.replace("\\", "/").split("/")[-1], " ".join(f"{y}:{edges[y]}" for y in sorted(most)))
