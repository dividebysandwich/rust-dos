"""Checks rust-dos's model of ir50_32.dll's 8-bit dither
(src/win32/vfw/indeo5.rs) against the probe's dump.

ir50pal.c writes C:\\IR50PAL.BIN: tagged records of each frame the DLL
compressed (`pack`) and of each picture it decoded (`<case><frame>`).
This wraps the compressed frames in an AVI, has FFmpeg decode them to
their YVU9 planes, and counts the pixels of cases 1 (8 bits at the
frame's size) and 5 (ICM_DECOMPRESSEX at twice it) whose index the
model gets wrong, and the output rows its misses fall in. Then, for
the frame's size, it gives each threshold of the model's matrices the
range of values that would miss no pixel, with the other thresholds
held, and the misses of the chroma averages rounded up instead of down,
and averaged with the block below before the block to the right.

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


def avg(a, b, up):
    return (a + b + up) >> 1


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
    # Each pixel at the frame's size: luma, U, V (averaged down and up),
    # its place in the matrices, and the DLL's index.
    pixels = []
    swapped = 0
    for case, zoom in (("1", 1), ("5", 2)):
        wrong = total = 0
        rows = {}
        for f in range(len(packs)):
            planes = yuv[f * size : (f + 1) * size]
            lum = planes[: W * H]
            u = planes[W * H : W * H + cw * ch]
            v = planes[W * H + cw * ch :]

            def ys(x, y):
                return lum[min(y, H - 1) * W + min(x, W - 1)]

            def c(p, x, y, up=0):
                bx, by = x // 4, y // 4

                def s(a, b):
                    return p[min(b, ch - 1) * cw + min(a, cw - 1)]

                def across(row):
                    return avg(s(bx, row), s(bx + 1, row), up) if x % 4 >= 2 else s(bx, row)

                return avg(across(by), across(by + 1), up) if y % 4 >= 2 else across(by)

            def c_down_first(p, x, y):
                bx, by = x // 4, y // 4

                def s(a, b):
                    return p[min(b, ch - 1) * cw + min(a, cw - 1)]

                def down(col):
                    return avg(s(col, by), s(col, by + 1), 0) if y % 4 >= 2 else s(col, by)

                return avg(down(bx), down(bx + 1), 0) if x % 4 >= 2 else down(bx)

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
                    if want != got:
                        wrong += 1
                        rows[oy] = rows.get(oy, 0) + 1
                    total += 1
                    if zoom == 1:
                        pixels.append((lv, c(u, x, y), c(v, x, y), c(u, x, y, 1), c(v, x, y, 1),
                                       oy % 4, ox % 4, got))
                        swapped += index(lv, c_down_first(u, x, y), c_down_first(v, x, y),
                                         oy % 4, ox % 4) != got
        where = ", ".join(f"row {r}: {n}" for r, n in sorted(rows.items()))
        print(f"case {case} (zoom {zoom}): {wrong} of {total} pixels differ from the model"
              + (f" ({where})" if rows else ""))

    # The thresholds that miss no pixel, one entry at a time.
    def level(y, t):
        return min(max((y - t) >> 4, 0), 13)

    def step(c, t):
        return min(max((c - t) >> 5, 0), 3)

    for name, table, part in (("luma", LUMA, 0), ("U", CHROMA_U, 1), ("V", CHROMA_V, 2)):
        ranges = []
        for row in range(4):
            line = []
            for col in range(4):
                ok = []
                for t in range(-64, 192):
                    fits = True
                    for lv, u, v, _, _, r, cl, got in pixels:
                        if (r, cl) != (row, col):
                            continue
                        k = got - 10
                        have = (k % 14, k // 14 % 4, k // 56)[part]
                        if (level(lv, t), step(u, t), step(v, t))[part] != have:
                            fits = False
                            break
                    if fits:
                        ok.append(t)
                line.append(f"{ok[0]}..{ok[-1]}" if ok else "none")
            ranges.append(" ".join(f"{x:>7}" for x in line))
        print(f"{name} thresholds that miss nothing, by row:")
        for r in ranges:
            print("  " + r)
    up = sum(
        index(lv, uu, vu, r, cl) != got for lv, _, _, uu, vu, r, cl, got in pixels
    )
    print(f"chroma averages rounded up: {up} of {len(pixels)} pixels differ")
    print(f"chroma averaged down the block first: {swapped} of {len(pixels)} pixels differ")


if __name__ == "__main__":
    main()
