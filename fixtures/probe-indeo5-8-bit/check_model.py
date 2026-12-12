"""Checks rust-dos's model of ir50_32.dll's 8-bit dither
(src/win32/vfw/indeo5.rs) against the probe's dump.

ir50pal.c writes C:\\IR50PAL.BIN: tagged records of each frame the DLL
compressed (`pack`) and of each picture it decoded (`<case><frame>`).
This wraps the compressed frames in an AVI, has FFmpeg decode them to
their YVU9 planes, and counts the pixels of cases 1 (8 bits at the
frame's size) and 5 (ICM_DECOMPRESSEX at twice it) whose index the
model gets wrong.

Usage: python check_model.py IR50PAL.BIN WORKDIR (FFmpeg on PATH).
"""

import os
import struct
import subprocess
import sys

W = H = 64
LUMA = [[22, 10, 18, 14], [18, 14, 22, 10], [10, 22, 14, 18], [14, 18, 10, 22]]
CHROMA_U = [[94, 82, 90, 74], [78, 86, 66, 70], [90, 74, 94, 82], [66, 70, 78, 86]]
CHROMA_V = [[66, 74, 70, 82], [86, 78, 94, 70], [70, 82, 66, 74], [94, 70, 86, 78]]


def records(path):
    data = open(path, "rb").read()
    out, i = [], 0
    while i + 8 <= len(data):
        tag = data[i : i + 4].decode("latin1")
        (n,) = struct.unpack("<I", data[i + 4 : i + 8])
        out.append((tag, data[i + 8 : i + 8 + n]))
        i += 8 + n
    return out


def chunk(cid, data):
    return cid.encode() + struct.pack("<I", len(data)) + data + b"\0" * (len(data) & 1)


def avi(frames):
    n = len(frames)
    avih = struct.pack("<14I", 66666, 0, 0, 0x10, n, 0, 1, 0, W, H, 0, 0, 0, 0)
    strh = struct.pack(
        "<4s4sIHHIIIIIIIIhhhh", b"vids", b"IV50", 0, 0, 0, 0, 1, 15, 0, n, 0,
        0xFFFFFFFF, 0, 0, 0, W, H,
    )
    iv50 = struct.unpack("<I", b"IV50")[0]
    strf = struct.pack("<IiiHHIIiiII", 40, W, H, 1, 24, iv50, W * H * 3, 0, 0, 0, 0)
    strl = chunk("LIST", b"strl" + chunk("strh", strh) + chunk("strf", strf))
    hdrl = chunk("LIST", b"hdrl" + chunk("avih", avih) + strl)
    movi, idx, off = b"", b"", 4
    for f in frames:
        c = chunk("00dc", f)
        idx += b"00dc" + struct.pack("<III", 0x10, off, len(f))
        movi += c
        off += len(c)
    body = b"AVI " + hdrl + chunk("LIST", b"movi" + movi) + chunk("idx1", idx)
    return b"RIFF" + struct.pack("<I", len(body)) + body


def index(y, u, v, row, col):
    level = min(max((y - LUMA[row][col]) >> 4, 0), 13)
    su = min(max((u - CHROMA_U[row][col]) >> 5, 0), 3)
    sv = min(max((v - CHROMA_V[row][col]) >> 5, 0), 3)
    return 10 + 14 * (4 * sv + su) + level


def main():
    dump, work = sys.argv[1], sys.argv[2]
    recs = records(dump)
    packs = [b for t, b in recs if t == "pack"]
    pics = {t: b for t, b in recs if t[0].isdigit()}
    os.makedirs(work, exist_ok=True)
    avi_path = os.path.join(work, "frames.avi")
    yuv_path = os.path.join(work, "planes.yuv")
    open(avi_path, "wb").write(avi(packs))
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-i", avi_path, "-f", "rawvideo",
         "-pix_fmt", "yuv410p", yuv_path],
        check=True,
    )
    yuv = open(yuv_path, "rb").read()
    cw, ch = W // 4, H // 4
    size = W * H + 2 * cw * ch
    for case, zoom in (("1", 1), ("5", 2)):
        wrong = total = 0
        for f in range(len(packs)):
            planes = yuv[f * size : (f + 1) * size]
            lum = planes[: W * H]
            u = planes[W * H : W * H + cw * ch]
            v = planes[W * H + cw * ch :]

            def ys(x, y):
                return lum[min(y, H - 1) * W + min(x, W - 1)]

            def c(p, x, y):
                bx, by = x // 4, y // 4

                def s(a, b):
                    return p[min(b, ch - 1) * cw + min(a, cw - 1)]

                def across(row):
                    return (s(bx, row) + s(bx + 1, row)) >> 1 if x % 4 >= 2 else s(bx, row)

                return (across(by) + across(by + 1)) >> 1 if y % 4 >= 2 else across(by)

            pic = pics["%s%03X" % (case, f)]
            ow, oh = zoom * W, zoom * H
            for oy in range(oh):
                for ox in range(ow):
                    x, y = ox // zoom, oy // zoom
                    if zoom == 2:
                        dx, dy = ox % 2, oy % 2
                        top = (ys(x, y) + ys(x + dx, y)) >> 1
                        bottom = (ys(x, y + dy) + ys(x + dx, y + dy)) >> 1
                        lv = (top + bottom) >> 1
                    else:
                        lv = ys(x, y)
                    want = index(lv, c(u, x, y), c(v, x, y), oy % 4, ox % 4)
                    # The DLL's pictures are bottom-up DIBs.
                    got = pic[(oh - 1 - oy) * ow + ox]
                    wrong += want != got
                    total += 1
        print(f"case {case} (zoom {zoom}): {wrong} of {total} pixels differ from the model")


if __name__ == "__main__":
    main()
