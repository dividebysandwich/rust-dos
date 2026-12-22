"""Write test.rc and its icons.

Four have a 32 by 32 image alone, and the last a 16 by 16 one too."""
from pathlib import Path
from struct import pack

EGA = [0, 0x800000, 0x008000, 0x808000, 0x000080, 0x800080, 0x008080,
       0xc0c0c0, 0x808080, 0xff0000, 0x00ff00, 0xffff00, 0x0000ff,
       0xff00ff, 0x00ffff, 0xffffff]


def image(size, bpp, palette, index, transparent):
    head = pack("<IiiHHIIiiII", 40, size, 2 * size, 1, bpp, 0, 0, 0, 0, 0, 0)
    colors = b"".join(pack("<I", c) for c in palette)
    pixels = bytearray()
    mask = b""
    for y in reversed(range(size)):
        row = 0
        bits = 0
        for x in range(size):
            clear = transparent(x, y)
            row = row << bpp | (0 if clear else index(x, y))
            bits = bits << 1 | clear
        pixels += row.to_bytes(size * bpp // 8, "big")
        mask += (bits << 32 - size).to_bytes(4, "big")
    return head + colors + bytes(pixels) + mask


def icon(name, bpp, *parts, sizes=(32,)):
    images = [image(size, bpp, *parts) for size in sizes]
    count = 0 if bpp == 8 else 1 << bpp
    at = 6 + 16 * len(sizes)
    data = pack("<HHH", 0, 1, len(sizes))
    for size, one in zip(sizes, images):
        data += pack("<BBBBHHII", size, size, count, 0, 1, bpp, len(one), at)
        at += len(one)
    Path(name).write_bytes(data + b"".join(images))


def bit(n, x, y):
    """Pixel (x, y) of a 2 by 2 block whose four pixels are n's bits."""
    return n >> (x % 2 + 2 * (y % 2)) & 1


# Black and white: each block of the first 16 is one of the 16 patterns.
# Below, the 16 colours beside white, black, themselves and each other.
def pairs(x, y):
    n = x // 2
    if y < 4:
        return 15 * bit(n, x, y)
    if y < 8:
        return n if x % 2 else 15
    if y < 12:
        return n if y % 2 else 0
    if y < 16:
        return n
    return (n + 5 * (y // 2 - 8)) % 16 if (x + y) % 2 else n


icon("pairs.ico", 4, EGA, pairs, lambda x, y: False)


# The mask: each pattern of clear pixels over black, white and red.
def solid(x, y):
    return (0, 15, 9, 12)[y // 2 % 4]


icon("mask.ico", 4, EGA, solid,
     lambda x, y: bool(y < 24 and bit(x // 2, x, y)) or y >= 30)

# 256 colours: greys and ramps, with neighbours 1 to 255 apart.
RAMP = [i * 0x010101 for i in range(128)]
RAMP += [(i * 2) << 16 | (255 - i * 2) << 8 | i for i in range(128)]
icon("ramp.ico", 8, RAMP, lambda x, y: (x * (y // 2 + 1) + 7 * y) % 256,
     lambda x, y: False)

# Two colours.
icon("mono.ico", 1, [0, 0xffffff], lambda x, y: bit(x // 2, x, y),
     lambda x, y: y >= 16 and bool(bit(x // 2, x + 1, y)))

# Each size has the same formula, so the pixels tell which was drawn.
icon("sizes.ico", 4, EGA, lambda x, y: (x + 3 * y) % 16,
     lambda x, y: (x + y) % 5 == 0, sizes=(32, 16))

Path("test.rc").write_text("1 ICON pairs.ico\n2 ICON mask.ico\n"
                           "3 ICON ramp.ico\n4 ICON mono.ico\n"
                           "5 ICON sizes.ico\n")
