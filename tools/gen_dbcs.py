"""Generate src/win32/nls/dbcs.bin, the tables of the double-byte code
pages of the East Asian Windows (932, 936, 949 and 950), from the Unicode
Consortium's mapping files.

The files are WINDOWS/CP932.TXT, CP936.TXT, CP949.TXT and CP950.TXT of
https://www.unicode.org/Public/MAPPINGS/VENDORS/MICSFT/. Download them
into a folder and run

    python tools/gen_dbcs.py FOLDER src/win32/nls/dbcs.bin

For each code page in that order, the file holds, little-endian:

- 128 u16: the characters of the single bytes 80h to FFh. A lead byte
  holds 0, and a byte the file leaves undefined stands for the character
  of its number, or U+F700 plus it where another byte has that character,
  as in the single-byte tables (gen_code_pages.py).
- 128 u8: for each byte 80h to FFh, the number of its row of double-byte
  characters, counting the lead bytes from 0, or FFh for a byte that
  isn't a lead byte.
- for each lead byte, 192 u16: the characters of its trail bytes 40h to
  FFh, 0 for a pair the file leaves undefined.

Bytes below 80h are ASCII in every one of these code pages, which the
script checks, and no trail byte is below 40h.
"""

import struct
import sys

CODE_PAGES = [932, 936, 949, 950]


def read(path):
    singles, leads, doubles = {}, [], {}
    for line in open(path, encoding="latin-1"):
        fields = line.split("#")[0].split()
        if not fields or not fields[0].startswith("0x"):
            continue
        code = int(fields[0], 16)
        if len(fields) == 1:
            if "DBCS LEAD BYTE" in line:
                leads.append(code)
            continue
        char = int(fields[1], 16)
        if code > 0xFF:
            doubles[code] = char
        else:
            singles[code] = char
    return singles, sorted(leads), doubles


def main(folder, path):
    out = bytearray()
    for cp in CODE_PAGES:
        singles, leads, doubles = read(f"{folder}/CP{cp}.TXT")
        for b in range(0x80):
            assert singles.get(b) == b, (cp, b)
        assert all(code & 0xFF >= 0x40 for code in doubles), cp
        assert all(code >> 8 in leads for code in doubles), cp
        defined = set(singles.values()) | set(doubles.values())
        for b in range(0x80, 0x100):
            if b in leads:
                char = 0
            else:
                char = singles.get(b, 0xF700 + b if b in defined else b)
            out += struct.pack("<H", char)
        for b in range(0x80, 0x100):
            out.append(leads.index(b) if b in leads else 0xFF)
        for lead in leads:
            for trail in range(0x40, 0x100):
                out += struct.pack("<H", doubles.get(lead << 8 | trail, 0))
    open(path, "wb").write(out)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
