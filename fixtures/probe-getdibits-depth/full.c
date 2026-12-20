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
   - P8.BIN, P4.BIN, P1.BIN: the 256x256 bitmap at 8, 4 and 1 bits
     with DIB_PAL_COLORS and the memory DC's default palette. The log
     gives every word of each table ("P8 ..."), and the same through
     the screen's DC ("D8 ..."), with a logical palette of 256 colours
     selected in the memory DC ("Q8 ...") and then realized ("R8 ..."),
     where entries 200 to 215 repeat entries 40 to 55. With that
     palette realized it reads the bitmap with DIB_RGB_COLORS too
     ("G8 ...": the hash of the table and of the indices).
   - K8.BIN: the 256x256 bitmap at 8 bits with a BITMAPCOREHEADER.
   - S8.BIN: scan lines 10 to 29 of it at 8 bits, bottom up.
   - B8.BIN: a 256x256 CreateBitmap of 16 bits a pixel set the same way,
     at 8 bits.

   Before each call, biSizeImage holds the marker 0xAAAA, and the log
   gives what it holds after. Each depth is also read with no bits
   buffer. The log gives the device's caps, the counts, the tables and
   how many values GetBitmapBits gave back as set.

   The calls of the new parts (P, D, Q, R, G and U) fill the table with
   CD bytes first, and log how many entries the call wrote, and they
   preset biXPelsPerMeter, biYPelsPerMeter and biClrImportant to 7777,
   8888 and 6666. The "U" lines read the 256x256 bitmap at each depth,
   with DIB_RGB_COLORS and DIB_PAL_COLORS, without and with the bits,
   with biClrUsed preset to 1 and to 5555, and log the header's fields
   after the call, the hash of the table and of the indices. The hashes
   are FNV-1a of 32 bits. */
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

/* FNV-1a, 32 bits, of `n` bytes. */
static unsigned long fnv(const BYTE *data, long n)
{
    unsigned long h = 0x811C9DC5UL;
    long i;
    for (i = 0; i < n; i++)
        h = (h ^ data[i]) * 16777619UL;
    return h;
}

/* The header for a call of the new parts: the table filled with CD
   bytes, so that the log can count the entries the call wrote, and
   the fields GetDIBits may write preset to markers, biClrUsed to
   `used`. */
static void marked(int width, int height, int bpp, DWORD used)
{
    header(width, height, bpp);
    memset(info.c, 0xCD, sizeof(info.c));
    info.h.biXPelsPerMeter = 0x7777;
    info.h.biYPelsPerMeter = 0x8888;
    info.h.biClrUsed = used;
    info.h.biClrImportant = 0x6666;
}

/* How many of the table's 256 quads, or 512 words, the call wrote. */
static int quads(void)
{
    int k, n = 0;
    for (k = 0; k < 256; k++)
        n += *(DWORD *)&info.c[k] != 0xCDCDCDCDUL;
    return n;
}

static int words(void)
{
    int k, n = 0;
    for (k = 0; k < 512; k++)
        n += ((WORD *)info.c)[k] != 0xCDCD;
    return n;
}

/* GetDIBits of `bmp` (256x256) through `dc` with DIB_PAL_COLORS at 8,
   4 and 1 bits: every word of the table, and the hash of the indices,
   which `save` also writes to C:\<name><bpp>.BIN. */
static void palette_depths(HDC dc, HBITMAP bmp, BYTE *dib, char name, int save_bits)
{
    static const int bpps[3] = {8, 4, 1};
    char file[16];
    int d, k, got;
    for (d = 0; d < 3; d++) {
        int bpp = bpps[d];
        long size = (long)((256 * bpp + 31) / 32 * 4) * 256;
        marked(256, -256, bpp, 0);
        memset(dib, 0, size);
        got = GetDIBits(dc, bmp, 0, 256, dib, (BITMAPINFO *)&info, DIB_PAL_COLORS);
        fprintf(out, "%c%d get=%d clrused=%lx sizeimage=%lx written=%d hash=%08lx\n",
                name, bpp, got, info.h.biClrUsed, info.h.biSizeImage, words(),
                fnv(dib, size));
        for (k = 0; k < 1 << bpp; k++) {
            if (k % 16 == 0)
                fprintf(out, "%s  words:", k ? "\n" : "");
            fprintf(out, " %04x", ((WORD *)info.c)[k]);
        }
        fprintf(out, "\n");
        if (save_bits) {
            sprintf(file, "C:\\%c%d.BIN", name, bpp);
            save(file, dib, size);
        }
    }
}

/* "V" lines: GetDIBits of 64x64 bitmaps of other kinds at 8, 4, 1, 16,
   24 and 32 bits with BI_RGB, and at 16 and 32 bits with BI_BITFIELDS
   ("16f", "32f"), with DIB_RGB_COLORS, and at 8, 4 and 1 bits with
   DIB_PAL_COLORS too, without and with the bits, biClrUsed preset to 1
   and to 5555, and with biClrUsed and biSizeImage 0 (mark=0). The
   bitmaps: m a monochrome bitmap of CreateBitmap; a, b, c, d, e and f
   DIB sections of 8, 4, 24, 1, 16 and 32 bits with BI_RGB; g and i DIB
   sections of 16 (5:6:5) and 32 bits with BI_BITFIELDS; h a bitmap
   compatible with the screen; w the 256x256 one read as 64x64. A section Windows doesn't make gets the line
   "V<x> none". */
static void others(HDC screen, HDC mem, HBITMAP high, BYTE *dib)
{
    static const int bpps[8] = {8, 4, 1, 16, 24, 32, 16, 32};
    static const int sections[8] = {8, 4, 24, 1, 16, 32, 16, 32};
    static const DWORD masks[2][3] = {{0xF800, 0x07E0, 0x001F},
                                      {0xFF0000, 0x00FF00, 0x0000FF}};
    static const DWORD used[3] = {1, 0x5555, 0};
    static const char names[] = "mabcdefgihw";
    HBITMAP bmps[11];
    void *bits;
    int s, d, k, with, pals, u, got;
    bmps[0] = CreateBitmap(64, 64, 1, 1, NULL);
    for (s = 0; s < 8; s++) {
        int bpp = sections[s];
        header(64, 64, bpp);
        for (k = 0; k < 256; k++) {
            info.c[k].rgbRed = (BYTE)k;
            info.c[k].rgbGreen = (BYTE)(255 - k);
            info.c[k].rgbBlue = (BYTE)(k * 7);
        }
        if (s >= 6) {
            info.h.biCompression = BI_BITFIELDS;
            memcpy(info.c, masks[s - 6], sizeof(masks[0]));
        }
        info.h.biSizeImage = 0;
        bits = NULL;
        bmps[1 + s] = CreateDIBSection(screen, (BITMAPINFO *)&info, DIB_RGB_COLORS, &bits,
                                       NULL, 0);
        if (bmps[1 + s] && bits)
            for (k = 0; k < (64 * bpp + 31) / 32 * 4 * 64; k++)
                ((BYTE *)bits)[k] = (BYTE)(k * 13);
    }
    bmps[9] = CreateCompatibleBitmap(screen, 64, 64);
    bmps[10] = high;
    GdiFlush();
    for (s = 0; s < 11; s++) {
        if (!bmps[s]) {
            fprintf(out, "V%c none\n", names[s]);
            continue;
        }
        for (d = 0; d < 8; d++) {
            int bpp = bpps[d], fields = d >= 6;
            long size = (long)((64 * bpp + 31) / 32 * 4) * 64;
            for (pals = 0; pals < (bpp <= 8 ? 2 : 1); pals++)
                for (with = 0; with < 2; with++)
                    for (u = 0; u < 3; u++) {
                        marked(64, -64, bpp, used[u]);
                        /* mark=0: biSizeImage 0 too, as a zeroed header. */
                        if (!used[u])
                            info.h.biSizeImage = 0;
                        if (fields)
                            info.h.biCompression = BI_BITFIELDS;
                        memset(dib, 0, size);
                        got = GetDIBits(mem, bmps[s], 0, 64, with ? dib : NULL,
                                        (BITMAPINFO *)&info,
                                        pals ? DIB_PAL_COLORS : DIB_RGB_COLORS);
                        fprintf(out, "V%c %d%s %s %s mark=%lx get=%d clrused=%lx"
                                " clrimportant=%lx xpels=%lx ypels=%lx sizeimage=%lx"
                                " compression=%lu written=%d\n",
                                names[s], bpp, fields ? "f" : "", pals ? "pal" : "rgb",
                                with ? "bits" : "nobits", used[u], got, info.h.biClrUsed,
                                info.h.biClrImportant, info.h.biXPelsPerMeter,
                                info.h.biYPelsPerMeter, info.h.biSizeImage,
                                info.h.biCompression, pals ? words() : quads());
                    }
        }
        if (s < 10)
            DeleteObject(bmps[s]);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    HDC screen, mem;
    HBITMAP bmp, wide, made;
    HPALETTE pal, old;
    LOGPALETTE *lp;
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
    if (GetDeviceCaps(screen, BITSPIXEL) != 16) {
        /* At another depth only the other kinds of bitmap: h is then
           that display's bitmap. */
        bmp = CreateCompatibleBitmap(screen, 256, 256);
        others(screen, mem, bmp, dib);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(NULL, screen);
        fprintf(out, "done\n");
        fclose(out);
        return 0;
    }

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

    /* DIB_PAL_COLORS with the memory DC's default palette, at each
       depth: every word, and the indices. */
    palette_depths(mem, bmp, dib, 'P', 1);
    /* The same through the screen's DC. */
    palette_depths(screen, bmp, dib, 'D', 0);

    /* A logical palette selected in the memory DC, then realized. */
    lp = malloc(sizeof(LOGPALETTE) + 255 * sizeof(PALETTEENTRY));
    if (!lp)
        return 1;
    lp->palVersion = 0x300;
    lp->palNumEntries = 256;
    for (k = 0; k < 256; k++) {
        int from = k >= 200 && k < 216 ? k - 160 : k;
        lp->palPalEntry[k].peRed = (BYTE)(from * 53 + 7);
        lp->palPalEntry[k].peGreen = (BYTE)(from * 97 + 31);
        lp->palPalEntry[k].peBlue = (BYTE)(from * 29 + 200);
        lp->palPalEntry[k].peFlags = 0;
    }
    pal = CreatePalette(lp);
    old = SelectPalette(mem, pal, FALSE);
    fprintf(out, "selected pal=%d old=%d\n", pal != NULL, old != NULL);
    palette_depths(mem, bmp, dib, 'Q', 0);
    fprintf(out, "realized=%u\n", RealizePalette(mem));
    palette_depths(mem, bmp, dib, 'R', 0);
    /* DIB_RGB_COLORS with it realized: the table and the indices. */
    for (k = 0; k < 3; k++) {
        static const int bpps[3] = {8, 4, 1};
        int bpp = bpps[k];
        long size = (long)((256 * bpp + 31) / 32 * 4) * 256;
        marked(256, -256, bpp, 0);
        memset(dib, 0, size);
        got = GetDIBits(mem, bmp, 0, 256, dib, (BITMAPINFO *)&info, DIB_RGB_COLORS);
        fprintf(out, "G%d get=%d quads=%d table=%08lx hash=%08lx\n", bpp, got, quads(),
                fnv((BYTE *)info.c, 4L << bpp), fnv(dib, size));
    }
    SelectPalette(mem, old, FALSE);
    DeleteObject(pal);

    /* biClrUsed and the header's other fields: preset to a marker, at
       each depth and usage, without and with the bits. */
    for (k = 0; k < 24; k++) {
        static const int bpps[3] = {8, 4, 1};
        static const DWORD used[2] = {1, 0x5555};
        int bpp = bpps[k % 3], pals = k / 3 % 2, with = k / 6 % 2;
        DWORD mark = used[k / 12];
        long size = (long)((256 * bpp + 31) / 32 * 4) * 256;
        marked(256, -256, bpp, mark);
        memset(dib, 0, size);
        got = GetDIBits(mem, bmp, 0, 256, with ? dib : NULL, (BITMAPINFO *)&info,
                        pals ? DIB_PAL_COLORS : DIB_RGB_COLORS);
        fprintf(out, "U%d %s %s mark=%lx get=%d clrused=%lx clrimportant=%lx"
                " xpels=%lx ypels=%lx sizeimage=%lx written=%d table=%08lx hash=%08lx\n",
                bpp, pals ? "pal" : "rgb", with ? "bits" : "nobits", mark, got,
                info.h.biClrUsed, info.h.biClrImportant, info.h.biXPelsPerMeter,
                info.h.biYPelsPerMeter, info.h.biSizeImage, pals ? words() : quads(),
                fnv((BYTE *)info.c, pals ? 2L << bpp : 4L << bpp),
                with ? fnv(dib, size) : 0);
    }

    /* The same header fields for other bitmaps: a monochrome one, DIB
       sections of 8, 4 and 24 bits, and the 16-bit display's bitmap,
       64x64, read at each depth with the bits. */
    others(screen, mem, bmp, dib);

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
