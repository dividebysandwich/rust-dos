"""Writes IN.BIN for ir32dith.c: the first 50 frames of three of A Fork
in the Tale's films, from an .iso of the first disc's data track (the
bin file's sectors, bytes 16 to 2063 of each).

    python films.py DISC1.ISO IN.BIN

Needs pycdlib. IN.BIN holds the game's own frames: keep it local."""
import io
import struct
import sys

import pycdlib

FILMS = ['/VID1/KD_55C~1.ALC;1', '/VID1/CA1_61~1.ALC;1', '/VID1/ME_58G~1.ALC;1']
FRAMES = 50


def film(iso, path):
    """The film's video format (strf) and its video frames (00dc), in
    order. The .ALC files are AVI files."""
    b = io.BytesIO()
    iso.get_file_from_iso_fp(b, iso_path=path)
    d = b.getvalue()
    frames, strf = [], []

    def walk(off, end):
        while off + 8 <= end:
            cid = d[off:off + 4]
            n = struct.unpack('<I', d[off + 4:off + 8])[0]
            if cid in (b'RIFF', b'LIST'):
                walk(off + 12, off + 8 + n)
            elif cid == b'strf' and not strf:
                strf.append(d[off + 8:off + 8 + n])
            elif cid == b'00dc':
                frames.append(d[off + 8:off + 8 + n])
            off += 8 + n + (n & 1)

    walk(0, len(d))
    return strf[0], frames


def main():
    iso = pycdlib.PyCdlib()
    iso.open(sys.argv[1])
    with open(sys.argv[2], 'wb') as out:
        out.write(struct.pack('<I', len(FILMS)))
        for path in FILMS:
            strf, frames = film(iso, path)
            frames = frames[:FRAMES]
            out.write(struct.pack('<I', len(strf)) + strf + struct.pack('<I', len(frames)))
            for f in frames:
                out.write(struct.pack('<I', len(f)) + f)
    iso.close()


if __name__ == '__main__':
    main()
