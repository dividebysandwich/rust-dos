/* CVIDSIZE.EXE: whether Windows 98 SE's Cinepak codec reads a frame to
 * the length in the frame's own header or only to the input format's
 * biSizeImage. Star Trek: Generations calls ICDecompress with a format
 * whose biSizeImage is smaller than most of its frames (#3771).
 *
 * It compresses a 640x320 picture with Cinepak (ICCompress), or reads
 * the frame from C:\CVID\FRAME.BIN when that file is there, and then
 * decompresses it three times to 24 bits, each with a decompressor of
 * its own: with biSizeImage a quarter of the frame's length, with 0,
 * and with the frame's length. For each it logs ICDecompress's answer
 * and a checksum of the picture, which is filled with 55h before.
 * Writes C:\CVID\LOG.TXT, and the frame it compressed to
 * C:\CVID\FRAME.BIN.
 */
#include <windows.h>
#include <vfw.h>
#include <stdio.h>
#include <string.h>

#define W 640
#define H 320
#define PIC (W * H * 3)

static BYTE src[PIC], out[PIC], frame[PIC];
static FILE *log_file;

static void put(const char *fmt, ...)
{
    va_list args;
    va_start(args, fmt);
    vfprintf(log_file, fmt, args);
    va_end(args);
    fflush(log_file);
}

static DWORD sum(const BYTE *p, DWORD n)
{
    DWORD s = 0, i;
    for (i = 0; i < n; i++)
        s = s * 31 + p[i];
    return s;
}

static void header(BITMAPINFOHEADER *bi, DWORD compression, WORD bits, DWORD size)
{
    memset(bi, 0, sizeof *bi);
    bi->biSize = sizeof *bi;
    bi->biWidth = W;
    bi->biHeight = H;
    bi->biPlanes = 1;
    bi->biBitCount = bits;
    bi->biCompression = compression;
    bi->biSizeImage = size;
}

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    BITMAPINFOHEADER in, outfmt;
    struct {
        BITMAPINFOHEADER bi;
        BYTE extra[64];
    } cfmt;
    HIC hic;
    DWORD len = 0, x, y, flags, ckid, i;
    DWORD sizes[3];
    FILE *f;
    log_file = fopen("C:\\CVID\\LOG.TXT", "w");
    if (!log_file)
        return 1;

    f = fopen("C:\\CVID\\FRAME.BIN", "rb");
    if (f) {
        len = fread(frame, 1, sizeof frame, f);
        fclose(f);
        put("frame read from FRAME.BIN: %lu bytes\n", len);
    } else {
        /* Noise over a gradient, so that the key frame is large. */
        DWORD seed = 12345;
        for (y = 0; y < H; y++)
            for (x = 0; x < W; x++) {
                BYTE *p = src + (y * W + x) * 3;
                seed = seed * 1103515245 + 12345;
                p[0] = (BYTE)(x + (seed >> 16));
                p[1] = (BYTE)(y * 2 + (seed >> 20));
                p[2] = (BYTE)((x ^ y) + (seed >> 24));
            }
        hic = ICOpen(ICTYPE_VIDEO, mmioFOURCC('c', 'v', 'i', 'd'), ICMODE_COMPRESS);
        put("ICOpen for compressing: %s\n", hic ? "a handle" : "none");
        if (!hic)
            goto end;
        header(&in, BI_RGB, 24, PIC);
        memset(&cfmt, 0, sizeof cfmt);
        x = ICCompressGetFormat(hic, (BITMAPINFO *)&in, (BITMAPINFO *)&cfmt);
        put("ICCompressGetFormat: %ld\n", (long)x);
        x = ICCompressBegin(hic, (BITMAPINFO *)&in, (BITMAPINFO *)&cfmt);
        put("ICCompressBegin: %ld\n", (long)x);
        flags = 0;
        ckid = 0;
        x = ICCompress(hic, ICCOMPRESS_KEYFRAME, &cfmt.bi, frame, &in, src, &ckid, &flags,
                       0, 0, 10000, NULL, NULL);
        len = cfmt.bi.biSizeImage;
        put("ICCompress: %ld, frame %lu bytes, header says %lu\n", (long)x, len,
            ((DWORD)frame[1] << 16) | ((DWORD)frame[2] << 8) | frame[3]);
        ICCompressEnd(hic);
        ICClose(hic);
        f = fopen("C:\\CVID\\FRAME.BIN", "wb");
        if (f) {
            fwrite(frame, 1, len, f);
            fclose(f);
        }
    }

    /* The smaller sizes first, each with a decompressor of its own, so
       that no picture is left from an earlier frame. */
    sizes[0] = len / 4;
    sizes[1] = 0;
    sizes[2] = len;
    header(&outfmt, BI_RGB, 24, PIC);
    for (i = 0; i < 3; i++) {
        hic = ICOpen(ICTYPE_VIDEO, mmioFOURCC('c', 'v', 'i', 'd'), ICMODE_DECOMPRESS);
        if (!hic) {
            put("ICOpen for decompressing: none\n");
            goto end;
        }
        header(&in, mmioFOURCC('c', 'v', 'i', 'd'), 24, sizes[i]);
        x = ICDecompressBegin(hic, (BITMAPINFO *)&in, (BITMAPINFO *)&outfmt);
        memset(out, 0x55, sizeof out);
        y = ICDecompress(hic, 0, &in, frame, &outfmt, out);
        put("biSizeImage %lu: begin %ld, ICDecompress %ld, picture %08lX\n", sizes[i],
            (long)x, (long)y, sum(out, PIC));
        ICDecompressEnd(hic);
        ICClose(hic);
    }
end:
    put("done\n");
    fclose(log_file);
    return 0;
}
