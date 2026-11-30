"""Which samples AVIFIL32's AVIStreamFindSample finds in audio.

python -I -B avifind4.py OUTDIR
OUTDIR must be new or empty. Makes small AVIs there and looks only at
those, with AVIStreamFindSample and the calls to open and close a stream.
Opens no codec and reads no sound. Each case runs in a child process of
its own, with a limit of 15 s. No case starts more than 60 s after the
script did.
"""
import ctypes as C
import os
import struct
import subprocess
import sys
import time
from ctypes import wintypes as W

ALIGN = 4
# Name, the chunks' sizes, dwSampleSize, dwLength.
CASES = [("whole", [12] * 4, ss, length) for ss in (0, 4) for length in (4, 12, 20)]
CASES += [("leftover", [14] * 4, ss, length) for ss in (0, 4) for length in (4, 14)]
CASES += [("short last", [12, 12, 12, 3], 0, 4), ("small", [3] * 6, 0, 6)]
FLAGS = (("pos", 0), ("next key", 0x11), ("prev key", 0x14), ("start key", 0x18),
         ("next any", 0x21), ("prev any", 0x24), ("start any", 0x28))


def ck(cc, d):
    return cc + struct.pack("<I", len(d)) + d + b"\0" * (len(d) & 1)


def lst(kind, d):
    return ck(b"LIST", kind + d)


def make(path, sizes, ss, length):
    strf = struct.pack("<HHIIHHH", 1, 2, 22050, 88200, ALIGN, 16, 0)
    big = max(sizes)
    strh = struct.pack("<4sIIHHIIIIIIIIhhhh", b"auds", 0, 0, 0, 0, 0, 1, 22050, 0,
                       length, big, 0, ss, 0, 0, 0, 0)
    avih = struct.pack("<14I", 66667, 44100, 0, 0x10, len(sizes), 0, 1, big, 0, 0, 0, 0, 0, 0)
    hdrl = lst(b"hdrl", ck(b"avih", avih) + lst(b"strl", ck(b"strh", strh) + ck(b"strf", strf)))
    movi, idx, at = b"", b"", 4
    for n in sizes:
        c = ck(b"00wb", b"\1" * n)
        idx += struct.pack("<4sIII", b"00wb", 0x10, at, n)
        movi += c
        at += len(c)
    with open(path, "xb") as f:
        f.write(ck(b"RIFF", b"AVI " + hdrl + lst(b"movi", movi) + ck(b"idx1", idx)))


def child(number, path):
    # No error box for this process if it crashes.
    C.windll.kernel32.SetErrorMode(3)
    _, sizes, ss, length = CASES[number]
    make(path, sizes, ss, length)
    A, P = C.WinDLL("avifil32"), C.c_void_p
    A.AVIStreamOpenFromFileW.argtypes = [C.POINTER(P), W.LPCWSTR, W.DWORD, W.LONG, W.UINT, P]
    A.AVIStreamOpenFromFileW.restype = C.c_long
    A.AVIStreamFindSample.argtypes = [P, W.LONG, W.LONG]
    A.AVIStreamFindSample.restype = W.LONG
    A.AVIStreamRelease.argtypes = [P]
    A.AVIFileInit()
    s = P()
    r = A.AVIStreamOpenFromFileW(C.byref(s), path, 0x73647561, 0, 0, None)
    print("open %08X" % (r & 0xFFFFFFFF), flush=True)
    if r:
        return
    last = max(sum(sizes) // ALIGN, length, len(sizes)) + 3
    for name, flags in FLAGS:
        found = ["%d:%d" % (at, A.AVIStreamFindSample(s, at, flags)) for at in range(-2, last + 1)]
        print("%-9s %s" % (name, " ".join(found)), flush=True)
    A.AVIStreamRelease(s)
    A.AVIFileExit()
    print("done", flush=True)


def main():
    if len(sys.argv) == 4 and sys.argv[1] == "--case":
        child(int(sys.argv[2]), sys.argv[3])
        return
    out = os.path.abspath(sys.argv[1])
    os.makedirs(out, exist_ok=True)
    if os.listdir(out):
        sys.exit("OUTDIR isn't empty")
    begin = time.monotonic()
    print("windows", sys.getwindowsversion()[:3], "pointer", C.sizeof(C.c_void_p), flush=True)
    for k, (name, sizes, ss, length) in enumerate(CASES):
        blocks = sum(n // ALIGN for n in sizes)
        print("== case %d: %s %s, dwSampleSize %d, dwLength %d, whole blocks %d" % (
            k, name, sizes, ss, length, blocks), flush=True)
        if time.monotonic() - begin > 60:
            print("NOT RUN: out of time")
            continue
        try:
            p = subprocess.run(
                [sys.executable, "-I", "-B", os.path.abspath(__file__), "--case", str(k),
                 os.path.join(out, "case%02d.avi" % k)],
                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, timeout=15)
            print(p.stdout.decode("utf-8", "replace").replace("\r", ""), end="")
            print("exit", p.returncode, flush=True)
        except subprocess.TimeoutExpired as e:
            print((e.stdout or b"").decode("utf-8", "replace").replace("\r", ""), end="")
            print("TIMEOUT", flush=True)
    print("== end")


main()
