"""Build a two-size 4-bpp icon with a distinct small image."""
from pathlib import Path
from struct import pack


def image(n):
    header = pack("<IiiHHIIiiII", 40, n, 2 * n, 1, 4, 0, 0, 0, 0, 16, 0)
    palette = b"".join(pack("<I", c) for c in [0, 0xffffff, 0xff0000,
                        0x00ff00, 0x0000ff] + [0] * 11)

    def transparent(x, y):
        return x >= 28 or (x + (y // 2 + y % 2)) % 3 == 0

    def index(x, y):
        if n == 16:
            return 3
        if x < 8:
            return x % 2
        if x < 16:
            return y % 2
        if x < 24:
            return 2 + x % 2 + y % 2
        return 0 if transparent(x, y) else 2

    pixels = bytes(index(x, y) * 16 + index(x + 1, y)
                   for y in reversed(range(n)) for x in range(0, n, 2))
    def row(y):
        if n == 16:
            return bytes(4)
        return pack(">I", sum(128 >> x for x in range(8)
                              if transparent(x + 24, y)))

    mask = b"".join(row(y) for y in reversed(range(n)))
    return header + palette + pixels + mask


large, small = image(32), image(16)
Path("test.ico").write_bytes(
    pack("<HHH", 0, 1, 2)
    + pack("<BBBBHHII", 32, 32, 16, 0, 1, 4, len(large), 38)
    + pack("<BBBBHHII", 16, 16, 16, 0, 1, 4, len(small), 38 + len(large))
    + large + small)
Path("test.rc").write_text('128 ICON "test.ico"')
