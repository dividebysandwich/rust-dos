"""What AVIFIL32 does with other audio formats, by dwSampleSize.

python -I win11-avi-size.py OUTDIR
(The script that ran had another usage line and not this note. See
win11-avi.md.)
Makes AVIs in OUTDIR with a 16-bit mono PCM stream at 22050 Hz: 8 chunks of
2940 bytes, length in blocks (11760), and byte i of the sound is
(i * 7 + i // 256) & 255. Reads only the audio: opens no codec.
"""
import ctypes as C
import os
import struct
import sys
from ctypes import wintypes as W


def ck(cc, d):
    return cc + struct.pack("<I", len(d)) + d + b"\0" * (len(d) & 1)


def lst(kind, d):
    return ck(b"LIST", kind + d)


def pattern(n):
    return bytes((i * 7 + i // 256) & 255 for i in range(n))


def make(path, sample_size, strf, scale, rate, length, chunks=8, size=2940, index=True):
    sound = pattern(chunks * size)
    strh = struct.pack(
        "<4sIIHHIIIIIIIIhhhh", b"auds", 0, 0, 0, 0, 0, scale, rate, 0,
        length, size, 0, sample_size, 0, 0, 0, 0)
    avih = struct.pack("<14I", 66667, 44100, 0, 0x10 if index else 0, chunks, 0, 1, size, 0, 0, 0, 0, 0, 0)
    hdrl = lst(b"hdrl", ck(b"avih", avih) + lst(b"strl", ck(b"strh", strh) + ck(b"strf", strf)))
    movi, idx, at = b"", b"", 4
    for i in range(chunks):
        c = ck(b"00wb", sound[i * size:(i + 1) * size])
        idx += struct.pack("<4sIII", b"00wb", 0x10, at, size)
        movi += c
        at += len(c)
    body = hdrl + lst(b"movi", movi) + (ck(b"idx1", idx) if index else b"")
    with open(path, "wb") as f:
        f.write(ck(b"RIFF", b"AVI " + body))


class Info(C.Structure):
    _fields_ = [(n, W.DWORD) for n in ("type", "handler", "flags", "caps")] + [
        ("priority", W.WORD), ("language", W.WORD)] + [
        (n, W.DWORD) for n in ("scale", "rate", "start", "length", "initial", "buffer", "quality", "sample")] + [
        ("rect", W.RECT), ("edits", W.DWORD), ("formats", W.DWORD), ("name", W.WCHAR * 64)]


A = C.WinDLL("avifil32")
P = C.c_void_p
A.AVIStreamOpenFromFileW.argtypes = [C.POINTER(P), W.LPCWSTR, W.DWORD, W.LONG, W.UINT, P]
A.AVIStreamInfoW.argtypes = [P, C.POINTER(Info), W.LONG]
A.AVIStreamRead.argtypes = [P, W.LONG, W.LONG, P, W.LONG, C.POINTER(W.LONG), C.POINTER(W.LONG)]
A.AVIStreamLength.argtypes = A.AVIStreamStart.argtypes = A.AVIStreamRelease.argtypes = [P]
A.AVIStreamSampleToTime.argtypes = A.AVIStreamTimeToSample.argtypes = [P, W.LONG]
for f in ("AVIStreamOpenFromFileW", "AVIStreamInfoW", "AVIStreamRead"):
    getattr(A, f).restype = C.c_long


def look(label, path, whole=None):
    print("==", label)
    s = P()
    r = A.AVIStreamOpenFromFileW(C.byref(s), path, 0x73647561, 0, 0, None)
    if r:
        print("  open %08X" % (r & 0xFFFFFFFF))
        return
    i = Info()
    r = A.AVIStreamInfoW(s, C.byref(i), C.sizeof(i))
    print("  info %08X scale %d rate %d start %d length %d sample size %d" % (
        r & 0xFFFFFFFF, i.scale, i.rate, i.start, i.length, i.sample))
    print("  AVIStreamLength", A.AVIStreamLength(s), "TimeToSample(1000)", A.AVIStreamTimeToSample(s, 1000))
    buf = C.create_string_buffer(65536)
    for start, n, cb in ((0, 1, 65536), (0, 3, 65536), (0, -1, 65536), (0, 0, 2940), (1, 1, 65536),
                         (2, 4, 65536), (7, 1, 65536), (8, 1, 65536), (20, 1, 65536),
                         (i.length, 1, 65536)):
        C.memset(buf, 0xEE, 65536)
        got, samples = W.LONG(-1), W.LONG(-1)
        r = A.AVIStreamRead(s, start, n, buf, cb, C.byref(got), C.byref(samples))
        where = ""
        if whole is not None and r == 0 and got.value > 0:
            d = buf.raw[:got.value]
            at = whole.find(d)
            where = "data at byte %d of the sound" % at if at >= 0 else "OTHER data"
        print("  read start %6d n %5d cb %5d -> %08X bytes %d samples %d %s" % (
            start, n, cb, r & 0xFFFFFFFF, got.value, samples.value, where))
    A.AVIStreamRelease(s)


d = sys.argv[1]
print("avifil32", sys.getwindowsversion()[:3], "pointer", C.sizeof(P))
A.AVIFileInit()
whole = pattern(8 * 2940)
N = 8 * 2940


def fmt(tag, channels, rate, avg, align, bits, extra=b""):
    return struct.pack("<HHIIHHH", tag, channels, rate, avg, align, bits, len(extra)) + extra


# name, dwSampleSize, format, scale, rate, length in the header
for name, ss, strf, scale, rate, length in (
    ("pcm8 mono, 0", 0, fmt(1, 1, 22050, 22050, 1, 8), 1, 22050, N),
    ("pcm16 stereo, 0", 0, fmt(1, 2, 22050, 88200, 4, 16), 1, 22050, N // 4),
    ("pcm16 mono, 0, one a chunk", 0, fmt(1, 1, 22050, 44100, 2, 16), 1, 15, 8),
    ("pcm16 mono, 4", 4, fmt(1, 1, 22050, 44100, 2, 16), 1, 22050, N // 2),
    ("adpcm align 4, 0", 0, fmt(2, 1, 22050, 11025, 4, 4), 4, 11025, N // 4),
    ("adpcm align 4, 0, one a chunk", 0, fmt(2, 1, 22050, 11025, 4, 4), 1, 15, 8),
    ("mp3 align 1, 0, one a chunk", 0, fmt(0x55, 1, 22050, 8000, 1, 0), 576, 22050, 8),
    ("mp3 align 1152, 0, one a chunk", 0, fmt(0x55, 1, 22050, 8000, 1152, 0), 576, 22050, 8),
):
    p = os.path.join(d, "p2_" + "".join(c if c.isalnum() else "_" for c in name) + ".avi")
    make(p, ss, strf, scale, rate, length)
    look(name, p, whole)
A.AVIFileExit()
