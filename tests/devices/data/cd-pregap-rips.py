"""Count what the first track's pregap holds in a redumper rip.

    python -I cd-pregap-rips.py RIP.scram...

A .scram file starts at LBA -45150 and keeps what the drive returned,
still scrambled, shifted by the write offset. This looks for the sectors
of LBA -150 to -1 by their sync, descrambles each (ECMA-130, Annex B) and
checks its EDC (ECMA-130, 14.3). It prints, for each file, the first
sector found and how many of LBA -100 to -1 read well, have a failing EDC
or have any user data that isn't zero. It prints none of the data.
"""

import struct
import sys

SECTOR = 2352
SYNC = bytes([0] + [0xFF] * 10 + [0])


def scrambler():
    table, register = bytearray(2340), 1
    for i in range(len(table)):
        for bit in range(8):
            table[i] |= (register & 1) << bit
            feedback = (register ^ (register >> 1)) & 1
            register = (register >> 1) | (feedback << 14)
    return table


def edc(data):
    value = 0
    for byte in data:
        value ^= byte
        for _ in range(8):
            value = (value >> 1) ^ (0xD8018001 if value & 1 else 0)
    return value


def bcd(byte):
    return (byte >> 4) * 10 + (byte & 15)


def sectors(path, table):
    """The pregap's sectors: {LBA: (EDC matches, any data)}."""
    with open(path, "rb") as file:
        file.seek((45150 - 160) * SECTOR)
        area = file.read(170 * SECTOR)
    found, at = {}, area.find(SYNC)
    while 0 <= at <= len(area) - SECTOR:
        raw = area[at : at + SECTOR]
        plain = raw[:12] + bytes(a ^ b for a, b in zip(raw[12:], table))
        lba = (bcd(plain[12]) * 60 + bcd(plain[13])) * 75 + bcd(plain[14]) - 150
        if plain[15] == 1 and -150 <= lba < 0:
            good = edc(plain[:2064]) == struct.unpack_from("<I", plain, 2064)[0]
            found[lba] = (good, any(plain[16:2064]))
        at = area.find(SYNC, at + 1)
    return found


def main():
    table = scrambler()
    for path in sys.argv[1:]:
        found = sectors(path, table)
        last = [v for lba, v in found.items() if lba >= -100]
        print(
            f"first {min(found, default=None)}, LBA -100 to -1:"
            f" good {sum(good for good, _ in last)},"
            f" failing EDC {sum(not good for good, _ in last)},"
            f" not found {100 - len(last)},"
            f" with data {sum(good and data for good, data in last)}"
        )


main()
