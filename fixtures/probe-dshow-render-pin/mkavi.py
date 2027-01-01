"""Write the films of render.c: a short film of one still picture, whose
pictures are uncompressed or of a made-up codec, with or without sound.

    python mkavi.py FOLDER

TEST.AVI has uncompressed pictures, BOTH.AVI these and PCM sound, and
PICT.AVI these and sound of the made-up format 7777h. PART.AVI has pictures
of the codec "ZZZZ" and PCM sound, and NONE.AVI the same pictures alone.
ALAW, ULAW, TRUE, GSM and MPA1.AVI have TEST.AVI's pictures and sound of
the formats of those names, silent or noise: only its header matters here.
"""

import pathlib
import struct
import sys

FRAMES, FPS, W, H, RATE = 10, 10, 64, 48, 22050


def chunk(tag, data):
    return tag + struct.pack("<I", len(data)) + data + b"\0" * (len(data) & 1)


def lst(kind, body):
    return chunk(b"LIST", kind + body)


# The header of each sound: tag, channels, rate, bytes a second, bytes a
# block, bits, and what follows.
SOUNDS = {
    "ALAW": (struct.pack("<HHIIHHH", 6, 1, 8000, 8000, 1, 8, 0), 800, 1),
    "ULAW": (struct.pack("<HHIIHHH", 7, 1, 8000, 8000, 1, 8, 0), 800, 1),
    "TRUE": (struct.pack("<HHIIHHHHH28x", 0x22, 1, 8000, 1067, 32, 1, 32, 1,
                         240), 96, 32),
    "GSM": (struct.pack("<HHIIHHHH", 0x31, 1, 8000, 1625, 65, 0, 2, 320),
            130, 65),
    "MPA1": (struct.pack("<HHIIHHHHIHHHII", 0x50, 2, 44100, 16000, 417, 0, 22,
                         1, 128000, 1, 1, 1, 0, 0), 1668, 417),
}


def film(codec, sound, header=None):
    size = W * H * 3
    handler = codec or b"DIB "
    strh = struct.pack("<4s4sIHHIIIIIIIIhhhh", b"vids", handler, 0, 0, 0, 0, 1,
                       FPS, 0, FRAMES, size, 0xFFFFFFFF, 0, 0, 0, W, H)
    code = struct.unpack("<I", codec)[0] if codec else 0
    strf = struct.pack("<IiiHHIIiiII", 40, W, H, 1, 24, code, size, 0, 0, 0, 0)
    streams = lst(b"strl", chunk(b"strh", strh) + chunk(b"strf", strf))
    per_frame = RATE // FPS
    if sound:
        strh = struct.pack("<4s4sIHHIIIIIIIIhhhh", b"auds", b"\0\0\0\0", 0, 0, 0,
                           0, 2, RATE * 2, 0, per_frame * FRAMES, RATE * 2,
                           0xFFFFFFFF, 2, 0, 0, 0, 0)
        strf = struct.pack("<HHIIHHH", sound, 1, RATE, RATE * 2, 2, 16, 0)
        if header:
            strf, piece, block = header
            rate = struct.unpack_from("<I", strf, 8)[0]
            strh = struct.pack("<4s4sIHHIIIIIIIIhhhh", b"auds", b"\0\0\0\0",
                               0, 0, 0, 0, block, rate, 0,
                               piece // block * FRAMES, rate, 0xFFFFFFFF,
                               block, 0, 0, 0, 0)
        streams += lst(b"strl", chunk(b"strh", strh) + chunk(b"strf", strf))
    avih = struct.pack("<14I", 1000000 // FPS, size * FPS, 0, 0x10, FRAMES, 0,
                       2 if sound else 1, size, W, H, 0, 0, 0, 0)
    chunks = []
    for _ in range(FRAMES):
        chunks.append((b"00dc" if codec else b"00db", b"\x40\x80\xC0" * (W * H)))
        if header:
            chunks.append((b"01wb", b"\x55" * header[1]))
        elif sound:
            wave = [8000 if k // 25 % 2 else -8000 for k in range(per_frame)]
            chunks.append((b"01wb", struct.pack(f"<{per_frame}h", *wave)))
    index, offset = b"", 4
    for tag, data in chunks:
        index += struct.pack("<4sIII", tag, 0x10, offset, len(data))
        offset += 8 + len(data) + (len(data) & 1)
    body = (b"AVI " + lst(b"hdrl", chunk(b"avih", avih) + streams)
            + lst(b"movi", b"".join(chunk(t, d) for t, d in chunks))
            + chunk(b"idx1", index))
    return b"RIFF" + struct.pack("<I", len(body)) + body


out = pathlib.Path(sys.argv[1])
(out / "TEST.AVI").write_bytes(film(None, 0))
(out / "BOTH.AVI").write_bytes(film(None, 1))
(out / "PICT.AVI").write_bytes(film(None, 0x7777))
(out / "PART.AVI").write_bytes(film(b"ZZZZ", 1))
(out / "NONE.AVI").write_bytes(film(b"ZZZZ", 0))
for name, header in SOUNDS.items():
    (out / f"{name}.AVI").write_bytes(film(None, 1, header))
