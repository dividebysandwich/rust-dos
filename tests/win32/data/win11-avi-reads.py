"""Where AVIFIL32 starts and ends reads of audio, by chunk size.

python -I -B win11-avi-reads.py OUTDIR
(The script that ran was named aviprobe3.py in its usage line and didn't
have this note. See win11-avi.md.)
OUTDIR must be new or empty. Makes small AVIs there and reads only those,
with AVIFIL32's stream functions. Opens no codec and plays nothing. Each
case runs in a child process of its own, with a limit of 15 s. No case
starts more than 180 s after the script did.

The sound is a sequence where each pair of bytes comes only once, so any
read of 2 bytes or more shows where it is from. W, U and S are the starts
of three rules, worked out from the chunks' sizes:
  W  each chunk has its whole blocks (a chunk smaller than one has none)
  U  each chunk has its blocks rounded up
  S  blocks run straight on across the chunks
"""
import ctypes as C
import os
import struct
import subprocess
import sys
import time
from ctypes import wintypes as W

BIG = 65536
CHUNKS = {
    4: (("control", [4] * 8), ("whole", [12] * 8), ("leftover", [14] * 8), ("small", [3] * 12),
        ("mixed", [3, 4, 14, 6, 2, 12]), ("short last", [12, 12, 12, 3])),
    1152: (("control", [1152] * 8), ("whole", [2304] * 8), ("leftover", [2940] * 8),
           ("small", [417] * 12), ("mixed", [417, 1152, 2940, 1300, 500, 2304]),
           ("short last", [2304, 2304, 2304, 700])),
}


def cases():
    out = []
    for align, sets in CHUNKS.items():
        for name, sizes in sets:
            for ss in (0, align, 1):
                total = sum(sizes)
                for length in dict.fromkeys((len(sizes), total // (ss or align), 2)):
                    out.append((align, name, sizes, ss, length))
    return out


def sound():
    s = bytearray()
    for i in range(256):
        s.append(i)
        for j in range(i + 1, 256):
            s += bytes((i, j))
    return bytes(s)


def ck(cc, d):
    return cc + struct.pack("<I", len(d)) + d + b"\0" * (len(d) & 1)


def lst(kind, d):
    return ck(b"LIST", kind + d)


def make(path, align, sizes, ss, length, data):
    if align == 4:
        strf = struct.pack("<HHIIHHH", 1, 2, 22050, 88200, 4, 16, 0)
        scale, rate = 1, 22050
    else:
        strf = struct.pack("<HHIIHHH", 0x55, 1, 22050, 8000, align, 0, 0)
        scale, rate = 1152, 22050
    big = max(sizes)
    strh = struct.pack("<4sIIHHIIIIIIIIhhhh", b"auds", 0, 0, 0, 0, 0, scale, rate, 0,
                       length, big, 0, ss, 0, 0, 0, 0)
    avih = struct.pack("<14I", 66667, 44100, 0, 0x10, len(sizes), 0, 1, big, 0, 0, 0, 0, 0, 0)
    hdrl = lst(b"hdrl", ck(b"avih", avih) + lst(b"strl", ck(b"strh", strh) + ck(b"strf", strf)))
    movi, idx, at, pos = b"", b"", 4, 0
    for n in sizes:
        c = ck(b"00wb", data[pos:pos + n])
        idx += struct.pack("<4sIII", b"00wb", 0x10, at, n)
        movi += c
        at += len(c)
        pos += n
    with open(path, "xb") as f:
        f.write(ck(b"RIFF", b"AVI " + hdrl + lst(b"movi", movi) + ck(b"idx1", idx)))


def starts(sizes, align, up):
    out, pos = [], 0
    for n in sizes:
        count = -(-n // align) if up else n // align
        out += [pos + k * align for k in range(count)]
        pos += n
    return out


def runs(d, whole):
    """d as runs of the sound: "FROM+LENGTH", or "?BYTE" for a lone byte."""
    out, i = [], 0
    while i < len(d):
        at = whole.find(d[i:i + 2]) if i + 2 <= len(d) else -1
        if at < 0:
            out.append("?%02X" % d[i])
            i += 1
            continue
        n = 2
        while i + n < len(d) and at + n < len(whole) and d[i + n] == whole[at + n]:
            n += 1
        out.append("%d+%d" % (at, n))
        i += n
    return " ".join(out)


class Info(C.Structure):
    _fields_ = [(n, W.DWORD) for n in ("type", "handler", "flags", "caps")] + [
        ("priority", W.WORD), ("language", W.WORD)] + [
        (n, W.DWORD) for n in ("scale", "rate", "start", "length", "initial", "buffer", "quality", "sample")] + [
        ("rect", W.RECT), ("edits", W.DWORD), ("formats", W.DWORD), ("name", W.WCHAR * 64)]


def child(number, path):
    # No error box for this process if it crashes.
    C.windll.kernel32.SetErrorMode(3)
    align, _, sizes, ss, length = cases()[number]
    whole = sound()[:sum(sizes)]
    make(path, align, sizes, ss, length, whole)
    A, P = C.WinDLL("avifil32"), C.c_void_p
    A.AVIStreamOpenFromFileW.argtypes = [C.POINTER(P), W.LPCWSTR, W.DWORD, W.LONG, W.UINT, P]
    A.AVIStreamInfoW.argtypes = [P, C.POINTER(Info), W.LONG]
    A.AVIStreamRead.argtypes = [P, W.LONG, W.LONG, P, W.LONG, C.POINTER(W.LONG), C.POINTER(W.LONG)]
    A.AVIStreamLength.argtypes = A.AVIStreamRelease.argtypes = [P]
    A.AVIStreamTimeToSample.argtypes = [P, W.LONG]
    for f in ("AVIStreamOpenFromFileW", "AVIStreamInfoW", "AVIStreamRead"):
        getattr(A, f).restype = C.c_long
    A.AVIFileInit()
    s, i = P(), Info()
    r = A.AVIStreamOpenFromFileW(C.byref(s), path, 0x73647561, 0, 0, None)
    print("open %08X" % (r & 0xFFFFFFFF), flush=True)
    if r:
        return
    r = A.AVIStreamInfoW(s, C.byref(i), C.sizeof(i))
    print("info %08X scale %d rate %d start %d length %d buffer %d sample size %d" % (
        r & 0xFFFFFFFF, i.scale, i.rate, i.start, i.length, i.buffer, i.sample))
    print("AVIStreamLength %d TimeToSample(1000) %d" % (
        A.AVIStreamLength(s), A.AVIStreamTimeToSample(s, 1000)), flush=True)
    rules = (("W", starts(sizes, align, False)), ("U", starts(sizes, align, True)),
             ("S", list(range(0, len(whole), align))))
    last = max(len(rules[1][1]), len(rules[2][1]), len(sizes)) + 2
    wanted = sorted({*range(last + 1), length - 1, length, length + 1})
    buf = C.create_string_buffer(BIG)
    reads = (("one", 1, BIG, True), ("three", 3, BIG, True), ("many", 1000, BIG, True),
             ("conv", -1, BIG, True), ("zero", 0, BIG, True), ("one-small", 1, align - 1, True),
             ("three-part", 3, 2 * align + 1, True), ("conv-small", -1, align - 1, True),
             ("conv-part", -1, 2 * align + 1, True), ("three-null", 3, 0, False),
             ("conv-null", -1, 0, False))
    for at in wanted:
        for what, n, cb, has in reads:
            C.memset(buf, 0xEE, BIG)
            got, count = W.LONG(-1), W.LONG(-1)
            r = A.AVIStreamRead(s, at, n, buf if has else None, cb, C.byref(got), C.byref(count))
            line = "%5d %-10s n %4d cb %5d -> %08X bytes %d samples %d" % (
                at, what, n, cb, r & 0xFFFFFFFF, got.value, count.value)
            if has:
                size = max(0, min(got.value, BIG))
                line += " [%s]" % runs(buf.raw[:size], whole)
                if buf.raw[size:].strip(b"\xEE"):
                    line += " MORE WRITTEN"
            if what == "one":
                for rule, place in rules:
                    line += " %s=%s" % (rule, place[at] if 0 <= at < len(place) else "none")
            print(line, flush=True)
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
    s = sound()
    assert len(s) == BIG and len({s[k:k + 2] for k in range(len(s) - 1)}) == len(s) - 1
    begin = time.monotonic()
    print("pid", os.getpid(), "windows", sys.getwindowsversion()[:3], "pointer", C.sizeof(C.c_void_p), flush=True)
    for k, (align, name, sizes, ss, length) in enumerate(cases()):
        print("== case %d: align %d, %s %s, dwSampleSize %d, dwLength %d" % (
            k, align, name, sizes, ss, length), flush=True)
        if time.monotonic() - begin > 180:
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
