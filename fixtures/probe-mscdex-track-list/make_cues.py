"""Writes the probe's test discs: CUE sheets with one BIN file per track,
data tracks as Mode 1 sectors of zeros with their sync and header,
audio tracks as silence. usage: make_cues.py OUT_FOLDER"""
import pathlib
import sys

# name: [(type, sectors, pregap sectors)], the pregap as INDEX 00
DISCS = {
    "d": [("data", 3000, 0)],
    "dd": [("data", 3000, 0), ("data", 1500, 150)],
    "daa": [("data", 3000, 0), ("audio", 750, 150), ("audio", 750, 0)],
    "ad": [("audio", 750, 0), ("data", 1500, 150)],
    "aad": [("audio", 750, 0), ("audio", 750, 0), ("data", 1500, 150)],
    "daad": [("data", 3000, 0), ("audio", 375, 300), ("audio", 75, 0),
             ("data", 3375, 225)],
    "dada": [("data", 3000, 0), ("audio", 750, 150), ("data", 1500, 150),
             ("audio", 750, 150)],
    "daadg": [("data", 3000, 0), ("audio", 750, 150), ("audio", 750, 0),
              ("data", 1500, 11400)],
    "a": [("audio", 1500, 0)],
}


def bcd(n):
    return (n // 10) << 4 | n % 10


def data_sector(lba):
    a = lba + 150
    head = bytes([bcd(a // 4500), bcd(a // 75 % 60), bcd(a % 75), 1])
    return b"\x00" + b"\xff" * 10 + b"\x00" + head + bytes(2336)


def main():
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    for name, tracks in DISCS.items():
        lines, lba = [], 0
        for n, (kind, length, gap) in enumerate(tracks, 1):
            fn = f"{name}-{n}.bin"
            total = gap + length
            with open(out / fn, "wb") as f:
                for i in range(total):
                    f.write(data_sector(lba + i) if kind == "data" else bytes(2352))
            lines.append(f'FILE "{fn}" BINARY')
            mode = "MODE1/2352" if kind == "data" else "AUDIO"
            lines.append(f"  TRACK {n:02d} {mode}")
            if gap:
                lines.append("    INDEX 00 00:00:00")
                lines.append(f"    INDEX 01 {gap // 4500:02d}:{gap // 75 % 60:02d}:{gap % 75:02d}")
            else:
                lines.append("    INDEX 01 00:00:00")
            lba += total
        (out / f"{name}.cue").write_text("\r\n".join(lines) + "\r\n")


main()
