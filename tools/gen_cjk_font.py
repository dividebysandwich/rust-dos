"""Generate src/win32/gdi32/cjk.bin, the glyphs GDI draws the characters
of the East Asian code pages (932, 936, 949 and 950) with when the
emulated Windows has no font of its own for them: GNU Unifont's, under
the SIL Open Font License 1.1 (THIRD-PARTY-NOTICES).

It takes Unifont's font-builds/unifont-VERSION.hex.gz from
https://unifoundry.com/pub/unifont/ and the Unicode Consortium's
mapping files that tools/gen_dbcs.py reads:

    python tools/gen_cjk_font.py unifont.hex.gz FOLDER \
        src/win32/gdi32/cjk.bin

The characters are those the code pages' double bytes reach, and their
single bytes from 80h up, which Unifont draws. The file is a zlib
stream of, little-endian:

- u32: the number of characters, n;
- n u16: the characters, in increasing order;
- n u8: each one's width in pixels, 8 or 16;
- n times 16 u16: each one's rows, top first, the leftmost pixel in
  bit 15.
"""

import gzip
import struct
import sys
import zlib

CODE_PAGES = [932, 936, 949, 950]


def reached(folder):
    chars = set()
    for cp in CODE_PAGES:
        for line in open(f"{folder}/CP{cp}.TXT", encoding="latin-1"):
            fields = line.split("#")[0].split()
            if len(fields) < 2 or not fields[0].startswith("0x"):
                continue
            code, char = int(fields[0], 16), int(fields[1], 16)
            if code >= 0x80 and char >= 0x80:
                chars.add(char)
    return chars


def glyphs(path):
    out = {}
    for line in gzip.open(path, "rt", encoding="ascii"):
        code, bits = line.strip().split(":")
        code = int(code, 16)
        if code > 0xFFFF:
            break
        if len(bits) == 32:
            rows = [int(bits[i : i + 2], 16) << 8 for i in range(0, 32, 2)]
            out[code] = (8, rows)
        elif len(bits) == 64:
            rows = [int(bits[i : i + 4], 16) for i in range(0, 64, 4)]
            out[code] = (16, rows)
    return out


def main(hex_path, folder, path):
    font = glyphs(hex_path)
    chars = sorted(c for c in reached(folder) if c in font)
    raw = bytearray(struct.pack("<I", len(chars)))
    for c in chars:
        raw += struct.pack("<H", c)
    for c in chars:
        raw.append(font[c][0])
    for c in chars:
        raw += struct.pack("<16H", *font[c][1])
    open(path, "wb").write(zlib.compress(bytes(raw), 9))
    print(f"{len(chars)} characters, {len(raw)} bytes, compressed")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3])
