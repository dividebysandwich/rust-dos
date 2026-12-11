/* ir32dith.c: the indexes Indeo 3's ir32_32.dll writes to an 8-bit
 * output, for a model of its dither (#3314).
 *
 * It decodes films three ways, each with a decompressor of its own:
 * ICM_DECOMPRESS to 24 bits, ICM_DECOMPRESS to 8 bits, and
 * ICM_DECOMPRESSEX to 8 bits at twice the size, as A Fork in the Tale's
 * DirectX mode does. The 8-bit outputs have the colours
 * ICM_DECOMPRESS_GET_PALETTE gave in their table.
 *
 * The films are those in C:\IR32D\IN.BIN, if it is there: a count of
 * films, then for each its BITMAPINFOHEADER's size and bytes, its count
 * of frames and each frame's size and bytes, all sizes as 32-bit
 * numbers. Then comes a film of SYN_FRAMES key frames that the DLL
 * compresses itself from pictures of 8 by 8 cells, each cell one colour,
 * whose Y, U and V go over a grid (`synthetic`). Every compressed frame
 * of it goes to the output too, so that another decoder can decode the
 * same frames.
 *
 * C:\IR32D\OUT.BIN gets records of a four-byte tag, a 32-bit length and
 * the bytes: "gpal" (GET_PALETTE's 256 RGBQUADs), "film" (the film's
 * BITMAPINFOHEADER), "cmp " (a compressed frame of the synthetic film),
 * and for each frame "r24 " (the 24-bit DIB), "i8  " (the 8-bit DIB)
 * and "i8x2" (the 8-bit DIB of twice the size), bottom-up as the DLL
 * wrote them. Each call's answer goes to C:\IR32D\LOG.TXT, whose last
 * line is "done". */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define ICM_USER 0x4000
#define SYN_W 320
#define SYN_H 240
#define SYN_FRAMES 12
#define MAX_FRAMES 64

typedef LRESULT(WINAPI *DRVPROC)(DWORD, HDRVR, UINT, LPARAM, LPARAM);
typedef struct {
    DWORD dwSize, fccType, fccHandler, dwVersion, dwFlags;
    LRESULT dwError;
    LPVOID pV1, pV2;
    DWORD dnDevNode;
} ICOPEN;
typedef struct {
    DWORD dwFlags;
    LPBITMAPINFOHEADER lpbiOutput;
    LPVOID lpOutput;
    LPBITMAPINFOHEADER lpbiInput;
    LPVOID lpInput;
    LPDWORD lpckid, lpdwFlags;
    LONG lFrameNum;
    DWORD dwFrameSize, dwQuality;
    LPBITMAPINFOHEADER lpbiPrev;
    LPVOID lpPrev;
} ICCOMP;
typedef struct {
    DWORD dwFlags;
    LPBITMAPINFOHEADER lpbiInput;
    LPVOID lpInput;
    LPBITMAPINFOHEADER lpbiOutput;
    LPVOID lpOutput;
    DWORD ckid;
} ICDEC;
typedef struct {
    DWORD dwFlags;
    LPBITMAPINFOHEADER lpbiSrc;
    LPVOID lpSrc;
    LPBITMAPINFOHEADER lpbiDst;
    LPVOID lpDst;
    int xDst, yDst, dxDst, dyDst;
    int xSrc, ySrc, dxSrc, dySrc;
} ICDECEX;
typedef struct {
    BITMAPINFOHEADER h;
    RGBQUAD c[256];
} BI8;

static FILE *log_;
static HANDLE dump;
static DRVPROC proc;
static int palette_written;

static void rec(const char *t, const void *p, DWORD n)
{
    DWORD done;
    WriteFile(dump, t, 4, &done, NULL);
    WriteFile(dump, &n, 4, &done, NULL);
    WriteFile(dump, p, n, &done, NULL);
}

static DWORD open_codec(DWORD mode)
{
    ICOPEN op;
    memset(&op, 0, sizeof op);
    op.dwSize = sizeof op;
    op.fccType = mmioFOURCC('v', 'i', 'd', 'c');
    op.fccHandler = mmioFOURCC('i', 'v', '3', '2');
    op.dwFlags = mode; /* ICMODE_COMPRESS 1, ICMODE_DECOMPRESS 2 */
    return (DWORD)proc(0, (HDRVR)1, DRV_OPEN, 0, (LPARAM)&op);
}

static DWORD read32(FILE *f)
{
    DWORD v = 0;
    fread(&v, 4, 1, f);
    return v;
}

static void fill_ex(ICDECEX *ex, BITMAPINFOHEADER *in, BYTE *frame, BI8 *out, void *pixels)
{
    memset(ex, 0, sizeof *ex);
    ex->lpbiSrc = in;
    ex->lpSrc = frame;
    ex->lpbiDst = &out->h;
    ex->lpDst = pixels;
    ex->dxDst = out->h.biWidth;
    ex->dyDst = out->h.biHeight;
    ex->dxSrc = in->biWidth;
    ex->dySrc = in->biHeight;
}

/* Decodes the n frames of `frames` (sizes in `sizes`), whose format is
 * `in`, the three ways, and writes the pictures. */
static void decode_film(BITMAPINFOHEADER *in, DWORD n, BYTE **frames, DWORD *sizes)
{
    static BI8 gp, out8, out8x2;
    BITMAPINFOHEADER out24;
    DWORD d24, d8, dx, k;
    long w = in->biWidth, h = in->biHeight;
    BYTE *p24 = malloc(w * h * 3), *p8 = malloc(w * h), *p8x2 = malloc(4 * w * h);
    ICDECEX ex;

    rec("film", in, sizeof *in);
    fprintf(log_, "film: %ld by %ld, %lu frames\n", w, h, n);
    memset(&out24, 0, sizeof out24);
    out24.biSize = 40;
    out24.biWidth = w;
    out24.biHeight = h;
    out24.biPlanes = 1;
    out24.biBitCount = 24;
    out24.biSizeImage = w * h * 3;
    d24 = open_codec(2);
    d8 = open_codec(2);
    dx = open_codec(2);
    memset(&gp, 0, sizeof gp);
    gp.h = out24;
    gp.h.biBitCount = 8;
    gp.h.biSizeImage = w * h;
    fprintf(log_, "  GET_PALETTE %ld\n",
            (long)proc(d8, (HDRVR)1, ICM_USER + 30, (LPARAM)in, (LPARAM)&gp));
    gp.h.biClrUsed = 256;
    if (!palette_written) rec("gpal", gp.c, sizeof gp.c);
    palette_written = 1;
    out8 = gp;
    out8x2 = gp;
    out8x2.h.biWidth = 2 * w;
    out8x2.h.biHeight = 2 * h;
    out8x2.h.biSizeImage = 4 * w * h;
    fill_ex(&ex, in, NULL, &out8x2, NULL);
    fprintf(log_, "  BEGIN %ld %ld %ld\n",
            (long)proc(d24, (HDRVR)1, ICM_USER + 12, (LPARAM)in, (LPARAM)&out24),
            (long)proc(d8, (HDRVR)1, ICM_USER + 12, (LPARAM)in, (LPARAM)&out8.h),
            (long)proc(dx, (HDRVR)1, ICM_USER + 60, (LPARAM)&ex, sizeof ex));
    for (k = 0; k < n; k++) {
        ICDEC dc;
        long r24, r8, rx;
        in->biSizeImage = sizes[k];
        memset(&dc, 0, sizeof dc);
        dc.lpbiInput = in;
        dc.lpInput = frames[k];
        dc.lpbiOutput = &out24;
        dc.lpOutput = p24;
        r24 = (long)proc(d24, (HDRVR)1, ICM_USER + 13, (LPARAM)&dc, sizeof dc);
        dc.lpbiOutput = &out8.h;
        dc.lpOutput = p8;
        r8 = (long)proc(d8, (HDRVR)1, ICM_USER + 13, (LPARAM)&dc, sizeof dc);
        fill_ex(&ex, in, frames[k], &out8x2, p8x2);
        rx = (long)proc(dx, (HDRVR)1, ICM_USER + 62, (LPARAM)&ex, sizeof ex);
        fprintf(log_, "  frame %lu: %lu bytes, %ld %ld %ld\n", k, sizes[k], r24, r8, rx);
        rec("r24 ", p24, w * h * 3);
        rec("i8  ", p8, w * h);
        rec("i8x2", p8x2, 4 * w * h);
    }
    proc(d24, (HDRVR)1, ICM_USER + 14, 0, 0);
    proc(d8, (HDRVR)1, ICM_USER + 14, 0, 0);
    proc(dx, (HDRVR)1, ICM_USER + 63, 0, 0);
    proc(d24, (HDRVR)1, DRV_CLOSE, 0, 0);
    proc(d8, (HDRVR)1, DRV_CLOSE, 0, 0);
    proc(dx, (HDRVR)1, DRV_CLOSE, 0, 0);
    free(p24);
    free(p8);
    free(p8x2);
}

static BYTE clamp(double v)
{
    return (BYTE)(v < 0 ? 0 : v > 255 ? 255 : v + 0.5);
}

/* Frame k's picture, bottom-up BGR: cell c (8 by 8, row by row from the
 * top) of frame k is number i = k * 1200 + c of a grid of Y, U and V:
 * U = 16 + 4 * (i % 57), V = 16 + 4 * (i / 57 % 57), and Y one of 32,
 * 80, 128, 176 and 224 by i / 3249, turned into RGB by BT.601 and
 * clamped. 12 frames of 1200 cells give 14400 cells. */
static void make(int k, BYTE *rgb)
{
    int x, y;
    for (y = 0; y < SYN_H; y++)
        for (x = 0; x < SYN_W; x++) {
            long i = (long)k * 1200 + (y / 8) * (SYN_W / 8) + x / 8;
            double Y = 32 + 48 * (i / 3249 % 5) - 16;
            double U = 16 + 4 * (i % 57) - 128, V = 16 + 4 * (i / 57 % 57) - 128;
            BYTE *p = rgb + ((SYN_H - 1 - y) * SYN_W + x) * 3;
            p[2] = clamp(1.164 * Y + 1.596 * V);
            p[1] = clamp(1.164 * Y - 0.391 * U - 0.813 * V);
            p[0] = clamp(1.164 * Y + 2.018 * U);
        }
}

static void synthetic(void)
{
    static BYTE rgb[SYN_W * SYN_H * 3], cbuf[sizeof(BITMAPINFOHEADER) + 64];
    static BYTE *frames[SYN_FRAMES];
    static DWORD sizes[SYN_FRAMES];
    BITMAPINFOHEADER in24, cbi;
    ICCOMP cc;
    DWORD c, ckid, flags;
    int k;

    memset(&in24, 0, sizeof in24);
    in24.biSize = 40;
    in24.biWidth = SYN_W;
    in24.biHeight = SYN_H;
    in24.biPlanes = 1;
    in24.biBitCount = 24;
    in24.biSizeImage = sizeof rgb;
    c = open_codec(1);
    memset(cbuf, 0, sizeof cbuf);
    fprintf(log_, "synthetic: COMPRESS_GET_FORMAT %ld",
            (long)proc(c, (HDRVR)1, ICM_USER + 4, (LPARAM)&in24, (LPARAM)cbuf));
    memcpy(&cbi, cbuf, sizeof cbi);
    fprintf(log_, ", COMPRESS_BEGIN %ld\n",
            (long)proc(c, (HDRVR)1, ICM_USER + 7, (LPARAM)&in24, (LPARAM)cbuf));
    for (k = 0; k < SYN_FRAMES; k++) {
        make(k, rgb);
        frames[k] = malloc(sizeof rgb);
        memset(&cc, 0, sizeof cc);
        cc.dwFlags = 1; /* ICCOMPRESS_KEYFRAME */
        cc.lpbiOutput = &cbi;
        cc.lpOutput = frames[k];
        cc.lpbiInput = &in24;
        cc.lpInput = rgb;
        cc.lpckid = &ckid;
        cc.lpdwFlags = &flags;
        cc.lFrameNum = k;
        cc.dwQuality = 10000;
        cbi.biSizeImage = sizeof rgb;
        fprintf(log_, "  COMPRESS %d: %ld,", k,
                (long)proc(c, (HDRVR)1, ICM_USER + 8, (LPARAM)&cc, sizeof cc));
        sizes[k] = cbi.biSizeImage;
        fprintf(log_, " %lu bytes\n", sizes[k]);
        rec("cmp ", frames[k], sizes[k]);
    }
    proc(c, (HDRVR)1, ICM_USER + 9, 0, 0);
    proc(c, (HDRVR)1, DRV_CLOSE, 0, 0);
    decode_film(&cbi, SYN_FRAMES, frames, sizes);
    for (k = 0; k < SYN_FRAMES; k++) free(frames[k]);
}

int main(void)
{
    static BYTE header[1024];
    static BYTE *frames[MAX_FRAMES];
    static DWORD sizes[MAX_FRAMES];
    FILE *f;
    HMODULE lib;
    DWORD films, film, n, k, size;

    log_ = fopen("C:\\IR32D\\LOG.TXT", "w");
    setvbuf(log_, NULL, _IONBF, 0);
    dump = CreateFileA("C:\\IR32D\\OUT.BIN", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS,
                       FILE_ATTRIBUTE_NORMAL, NULL);
    f = fopen("C:\\IR32D\\IN.BIN", "rb");
    lib = LoadLibraryA("C:\\WINDOWS\\SYSTEM\\IR32_32.DLL");
    fprintf(log_, "LoadLibrary %s, input %s\n", lib ? "ok" : "failed", f ? "open" : "missing");
    if (!lib || dump == INVALID_HANDLE_VALUE) return 1;
    proc = (DRVPROC)GetProcAddress(lib, "DriverProc");
    proc(0, (HDRVR)1, DRV_LOAD, 0, 0);
    proc(0, (HDRVR)1, DRV_ENABLE, 0, 0);

    films = f ? read32(f) : 0;
    for (film = 0; film < films; film++) {
        size = read32(f);
        fread(header, 1, size, f);
        n = read32(f);
        if (n > MAX_FRAMES) n = MAX_FRAMES;
        for (k = 0; k < n; k++) {
            sizes[k] = read32(f);
            frames[k] = malloc(sizes[k]);
            fread(frames[k], 1, sizes[k], f);
        }
        decode_film((BITMAPINFOHEADER *)header, n, frames, sizes);
        for (k = 0; k < n; k++) free(frames[k]);
    }
    synthetic();
    FlushFileBuffers(dump);
    CloseHandle(dump);
    /* Windows 98 writes a file's data to the disk some seconds after
     * the program wrote it; the log's last line comes after that. */
    Sleep(30000);
    fprintf(log_, "done\n");
    fclose(log_);
    return 0;
}
