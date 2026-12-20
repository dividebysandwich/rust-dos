/* FULL.EXE: what GetDIBits gives at 8, 4 and 1 bits a pixel for every
   value a bitmap of a 16-bit display can hold. Writes C:\FULL.LOG,
   which ends with "done", and these files of indices:

   - F8.BIN, F4.BIN, F1.BIN: a 256x256 CreateCompatibleBitmap of the
     screen whose pixel (x, y) SetBitmapBits sets to y * 256 + x, read
     at 8, 4 and 1 bits, top down, with the screen DC's default
     palette: rows of 256, 128 and 32 bytes.
   - C8.BIN, C4.BIN, C1.BIN: a 512x256 one whose pixels (2k, y) and
     (2k + 1, y) both hold y * 256 + k, so that every value is in an
     even column and in an odd one: rows of 512, 256 and 64 bytes.
   - P8.BIN: the 256x256 bitmap at 8 bits with DIB_PAL_COLORS.
   - K8.BIN: the same with a BITMAPCOREHEADER.
   - S8.BIN: scan lines 10 to 29 of it at 8 bits, bottom up.
   - B8.BIN: a 256x256 CreateBitmap of 16 bits a pixel set the same way,
     at 8 bits.

   Before each call, biSizeImage holds the marker 0xAAAA, and the log
   gives what it holds after. Each depth is also read with no bits
   buffer. The log gives the device's caps, the counts, the tables and
   how many values GetBitmapBits gave back as set. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MARKER 0xAAAAUL

static struct {
    BITMAPINFOHEADER h;
    RGBQUAD c[256];
} info;

static struct {
    BITMAPCOREHEADER h;
    RGBTRIPLE c[256];
} core;

static FILE *out;

static void save(const char *name, const void *data, size_t n)
{
    FILE *f = fopen(name, "wb");
    if (f) {
        fwrite(data, 1, n, f);
        fclose(f);
    }
}

static void header(int width, int height, int bpp)
{
    memset(&info, 0, sizeof(info));
    info.h.biSize = sizeof(BITMAPINFOHEADER);
    info.h.biWidth = width;
    info.h.biHeight = height;
    info.h.biPlanes = 1;
    info.h.biBitCount = (WORD)bpp;
    info.h.biCompression = BI_RGB;
    info.h.biSizeImage = MARKER;
}

static void table(int bpp)
{
    int k;
    for (k = 0; k < 1 << bpp; k++)
        fprintf(out, "  table %3d: %02x%02x%02x\n", k, info.c[k].rgbRed,
                info.c[k].rgbGreen, info.c[k].rgbBlue);
}

/* GetDIBits of `bmp` at each depth into `dib`, without the bits and
   with them; `name` is the files' first letter. */
static void depths(HDC mem, HBITMAP bmp, int width, int height, BYTE *dib,
                   char name, int tables)
{
    static const int bpps[3] = {8, 4, 1};
    char file[16];
    int d, got;
    for (d = 0; d < 3; d++) {
        int bpp = bpps[d];
        long size = (long)((width * bpp + 31) / 32 * 4) * height;
        header(width, -height, bpp);
        got = GetDIBits(mem, bmp, 0, height, NULL, (BITMAPINFO *)&info, DIB_RGB_COLORS);
        fprintf(out, "%c%d nobits=%d clrused=%lu sizeimage=%lx\n", name, bpp, got,
                info.h.biClrUsed, info.h.biSizeImage);
        header(width, -height, bpp);
        memset(dib, 0, size);
        got = GetDIBits(mem, bmp, 0, height, dib, (BITMAPINFO *)&info, DIB_RGB_COLORS);
        fprintf(out, "%c%d get=%d clrused=%lu sizeimage=%lx\n", name, bpp, got,
                info.h.biClrUsed, info.h.biSizeImage);
        if (tables)
            table(bpp);
        sprintf(file, "C:\\%c%d.BIN", name, bpp);
        save(file, dib, size);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HDC screen, mem;
    HBITMAP bmp, wide, made;
    WORD *bits = malloc(131072L * 2);
    WORD *back = malloc(65536L * 2);
    BYTE *dib = malloc(131072L);
    long i, same = 0;
    int got, k;
    (void)inst;
    (void)prev;
    (void)cmd;
    (void)show;
    out = fopen("C:\\FULL.LOG", "w");
    if (!out || !bits || !back || !dib)
        return 1;
    screen = GetDC(NULL);
    fprintf(out, "bits=%d planes=%d\n", GetDeviceCaps(screen, BITSPIXEL),
            GetDeviceCaps(screen, PLANES));
    mem = CreateCompatibleDC(screen);

    bmp = CreateCompatibleBitmap(screen, 256, 256);
    for (i = 0; i < 65536; i++)
        bits[i] = (WORD)i;
    fprintf(out, "set=%ld\n", SetBitmapBits(bmp, 65536L * 2, bits));
    fprintf(out, "get=%ld\n", GetBitmapBits(bmp, 65536L * 2, back));
    for (i = 0; i < 65536; i++)
        same += back[i] == bits[i];
    fprintf(out, "same=%ld\n", same);
    for (i = 0; i < 65536; i += 4097)
        fprintf(out, "back %04lx -> %04x\n", i, back[i]);
    depths(mem, bmp, 256, 256, dib, 'F', 1);

    /* DIB_PAL_COLORS: the table's words and the indices. */
    header(256, -256, 8);
    memset(dib, 0, 65536);
    got = GetDIBits(mem, bmp, 0, 256, dib, (BITMAPINFO *)&info, DIB_PAL_COLORS);
    fprintf(out, "P8 get=%d sizeimage=%lx words:", got, info.h.biSizeImage);
    for (k = 0; k < 16; k++)
        fprintf(out, " %04x", ((WORD *)info.c)[k]);
    fprintf(out, "\n");
    save("C:\\P8.BIN", dib, 65536);

    /* A BITMAPCOREHEADER. */
    memset(&core, 0, sizeof(core));
    core.h.bcSize = sizeof(BITMAPCOREHEADER);
    core.h.bcWidth = 256;
    core.h.bcHeight = 256;
    core.h.bcPlanes = 1;
    core.h.bcBitCount = 8;
    memset(dib, 0, 65536);
    got = GetDIBits(mem, bmp, 0, 256, dib, (BITMAPINFO *)&core, DIB_RGB_COLORS);
    fprintf(out, "K8 get=%d triples:", got);
    for (k = 0; k < 256; k += 37)
        fprintf(out, " %d=%02x%02x%02x", k, core.c[k].rgbtRed, core.c[k].rgbtGreen,
                core.c[k].rgbtBlue);
    fprintf(out, "\n");
    save("C:\\K8.BIN", dib, 65536);

    /* Scan lines 10 to 29, bottom up. */
    header(256, 256, 8);
    memset(dib, 0, 65536);
    got = GetDIBits(mem, bmp, 10, 20, dib, (BITMAPINFO *)&info, DIB_RGB_COLORS);
    fprintf(out, "S8 get=%d sizeimage=%lx\n", got, info.h.biSizeImage);
    save("C:\\S8.BIN", dib, 20L * 256);

    /* Every value in an even and in an odd column. */
    wide = CreateCompatibleBitmap(screen, 512, 256);
    for (i = 0; i < 131072; i++)
        bits[i] = (WORD)((i >> 9 << 8) | (i & 511) >> 1);
    fprintf(out, "wide set=%ld\n", SetBitmapBits(wide, 131072L * 2, bits));
    depths(mem, wide, 512, 256, dib, 'C', 0);

    /* A bitmap of CreateBitmap, 16 bits a pixel. */
    made = CreateBitmap(256, 256, 1, 16, NULL);
    for (i = 0; i < 65536; i++)
        bits[i] = (WORD)i;
    fprintf(out, "made set=%ld\n", SetBitmapBits(made, 65536L * 2, bits));
    header(256, -256, 8);
    memset(dib, 0, 65536);
    got = GetDIBits(mem, made, 0, 256, dib, (BITMAPINFO *)&info, DIB_RGB_COLORS);
    fprintf(out, "B8 get=%d sizeimage=%lx\n", got, info.h.biSizeImage);
    table(8);
    save("C:\\B8.BIN", dib, 65536);

    DeleteDC(mem);
    DeleteObject(bmp);
    DeleteObject(wide);
    DeleteObject(made);
    ReleaseDC(NULL, screen);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
