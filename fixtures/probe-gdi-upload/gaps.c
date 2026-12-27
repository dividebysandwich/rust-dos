/* GAPS16.EXE and GAPS32.EXE: the cases of SetDIBits and of the calls
   beside it that the other probes leave open. Logs C:\GAPS.LOG.

   - colors: RLE8, RLE4 and uncompressed bits with a color table into
     1-bit targets, every entry of a random table, as the bit each got:
     a monochrome bitmap and DIB sections of black and white, of two
     random colors and of white and black.
   - blits (Win32): 16- (5:5:5 and 5:6:5), 24- and 32-bit random colors
     into 1-, 4- and 8-bit sections by BitBlt and StretchBlt from a
     section of the source's format and from a bitmap of the display's,
     and by StretchDIBits and SetDIBitsToDevice: how many pixels got
     another entry than SetDIBits gave them, and the first of those.
   - errors: what SetDIBits returns and GetLastError gives (Win32) for
     calls that fail, after SetLastError(0).
   - marks: whether RLE codes into a 1-bit section leave a DC of its
     own (CreateDC) making 1-bit bitmaps, for calls that set nothing;
     and, for windows' DCs and the screen's, each DC's handle, and
     whether it makes 1-bit bitmaps before, after and once given again.
   - few: the rows RLE codes of fewer lines set in 1-bit bitmaps, and
     what they return.
   - sizes: CreateDIBitmap's and CreateBitmap's sizes past 0x7FFF, and
     which bitmaps of GDI's SetDIBits and a memory DC take.
   - wide: 16-bit line counts past 0x7FFF, the rows they set and what
     they return, the memory around the bits known. Last, for those
     that read past the bits may fault.

   GAPST32.EXE (-dMORE_TABLES) has colors and blits alone, into 1-bit
   sections of other tables: white then black, the random pair the
   other way, c0c0c0 then 404040 and back, ffffff then 000080, 003c00
   then 0000c8 and back, ff0000 then 006600 and back, and c80000 then
   006400 and back.

   GAPSW32.EXE (-dSPLIT_TABLES) is GAPST32.EXE with tables that the
   rules for the entry nearer white tell apart: ff0000 then 787878,
   which the squared distance from white orders one way and HSL
   lightness the other; 0000ff then 00fa00, which the squared distance
   orders one way and a 3:4:2 weighted one, or one of 5-bit channels,
   the other; and ff0000 then 0000ff, equally near white by the
   squared distance and by lightness. Each also the other way round.

   GAPSE32.EXE (-dMORE_ERRORS) logs the last error, and whether a DC
   was marked, of cases errors and marks leave out: RLE codes of no
   size, sections wider, shorter and taller than the DIB, no
   BITMAPINFO, and CreateDIBitmap's other failures.

   ONEBIT32.EXE (-dONE_BIT) has RLE codes into monochrome bitmaps alone:
   whole pictures of several sizes and all their line counts.

   ONEM32.EXE (-dONE_MORE) has only the line counts, of widths that
   tell the rows' units apart, into monochrome bitmaps and into 1-bit
   sections, as tall as the DIB and taller. ONEMT32.EXE (-dONE_TALL)
   has only the taller ones, sections first.

   CreateDIBSection is taken from GDI by name in Win16, whose import
   library for Windows 3.1 lacks it. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

#ifdef SPLIT_TABLES
#define MORE_TABLES
#endif

#ifdef _WIN32
#define HUGEP
#define ALLOC_FLAGS GMEM_FIXED
#else
#define HUGEP __huge
#define ALLOC_FLAGS GMEM_MOVEABLE
#endif

typedef BYTE HUGEP *HPB;

#define W 64
#define H 40
/* Around the bits: bytes of color 3 (blue). */
#define PAD 80000L
#define ROOM 40000L

typedef struct {
    BITMAPINFOHEADER header;
    RGBQUAD colors[256];
} INFO;

static INFO dib, table;
static HPB around, bits;
static HFILE log_file;
static HINSTANCE self;
static HDC screen, memory;
static unsigned long seed;

#ifndef _WIN32
typedef HBITMAP(FAR PASCAL *SECTION)(HDC, BITMAPINFO FAR *, UINT, void FAR *FAR *, DWORD, DWORD);
static SECTION make_section;
#endif

/* The log is closed after each line, so that it keeps what came before
   a call that faults. */
static void say(const char *text)
{
    _lwrite(log_file, text, strlen(text));
    _lclose(log_file);
    log_file = _lopen("C:\\GAPS.LOG", OF_WRITE);
    _llseek(log_file, 0, 2);
}

static unsigned rnd(void)
{
    seed = seed * 1103515245UL + 12345UL;
    return (unsigned)(seed >> 16) & 0x7FFF;
}

static void color(RGBQUAD *q, unsigned r, unsigned g, unsigned b)
{
    q->rgbRed = (BYTE)r;
    q->rgbGreen = (BYTE)g;
    q->rgbBlue = (BYTE)b;
    q->rgbReserved = 0;
}

static void header(INFO *d, long w, long h, unsigned bpp, DWORD compression)
{
    memset(&d->header, 0, sizeof(d->header));
    d->header.biSize = sizeof(d->header);
    d->header.biWidth = w;
    d->header.biHeight = h;
    d->header.biPlanes = 1;
    d->header.biBitCount = (WORD)bpp;
    d->header.biCompression = compression;
}

static HBITMAP section(HDC dc, void FAR *FAR *p)
{
#ifdef _WIN32
    return CreateDIBSection(dc, (BITMAPINFO *)&table, DIB_RGB_COLORS, p, NULL, 0);
#else
    return make_section ? make_section(dc, (BITMAPINFO FAR *)&table, DIB_RGB_COLORS, p, 0, 0) : 0;
#endif
}

/* Sections' tables. RANDOM's first two entries are dark and then
   bright; RANDOM_SWAPPED has them the other way. SILVER_DARK is c0c0c0
   then 404040, DARK_SILVER the reverse, WHITE_NAVY ffffff then 000080.
   GREEN_BLUE is 003c00 then 0000c8, which 2R+5G+B orders one way and
   R+2G+B and the distance from white the other; RED_GREEN ff0000 then
   006600, equal by 2R+5G+B; BLUE_GREEN and GREEN_RED the reverse.
   DIM_RED_GREEN is c80000 then 006400, equal by R+2G+B, where the red
   is nearer white; GREEN_DIM_RED the reverse. RED_GREY to BLUE_RED are
   SPLIT_TABLES' (above). */
enum { GREY, BLACK_WHITE, RANDOM, WHITE_BLACK, RANDOM_SWAPPED, SILVER_DARK, DARK_SILVER,
       WHITE_NAVY, GREEN_BLUE, BLUE_GREEN, RED_GREEN, GREEN_RED, DIM_RED_GREEN,
       GREEN_DIM_RED, RED_GREY, GREY_RED, BLUE_LIME, LIME_BLUE, RED_BLUE, BLUE_RED };
static const char *const table_names[20] = {
    "grey",           "black and white",  "random",           "white and black",
    "random swapped", "silver then dark", "dark then silver", "white then navy",
    "green then blue", "blue then green", "red then green",   "green then red",
    "dim red then green", "green then dim red", "red then grey", "grey then red",
    "blue then lime", "lime then blue", "red then blue", "blue then red"};

static HBITMAP target(HDC dc, int section_bpp, int which, int w, int h)
{
    void FAR *p;
    unsigned k;
    if (section_bpp == 0)
        return CreateBitmap(w, h, 1, 1, NULL);
    if (section_bpp < 0)
        return CreateCompatibleBitmap(dc, w, h);
    header(&table, w, h, section_bpp, BI_RGB);
    seed = 31337;
    for (k = 0; k < 256; ++k) {
        if (which == RANDOM || which == RANDOM_SWAPPED) {
            unsigned r = rnd() & 255, g = rnd() & 255, b = rnd() & 255;
            unsigned at = which == RANDOM_SWAPPED && k < 2 ? 1 - k : k;
            color(&table.colors[at], r, g, b);
        } else if (which >= SILVER_DARK) {
            static const BYTE pairs[15][2][3] = {
                {{192, 192, 192}, {64, 64, 64}}, {{64, 64, 64}, {192, 192, 192}},
                {{255, 255, 255}, {0, 0, 128}},  {{0, 60, 0}, {0, 0, 200}},
                {{0, 0, 200}, {0, 60, 0}},       {{255, 0, 0}, {0, 102, 0}},
                {{0, 102, 0}, {255, 0, 0}},     {{200, 0, 0}, {0, 100, 0}},
                {{0, 100, 0}, {200, 0, 0}},   {{255, 0, 0}, {120, 120, 120}},
                {{120, 120, 120}, {255, 0, 0}}, {{0, 0, 255}, {0, 250, 0}},
                {{0, 250, 0}, {0, 0, 255}},   {{255, 0, 0}, {0, 0, 255}},
                {{0, 0, 255}, {255, 0, 0}}};
            const BYTE *c = pairs[which - SILVER_DARK][k & 1];
            color(&table.colors[k], c[0], c[1], c[2]);
        } else if (which == GREY) {
            color(&table.colors[k], k, k, k);
        } else {
            unsigned v = (which == BLACK_WHITE) == (k == 1) ? 255 : 0;
            color(&table.colors[k], v, v, v);
        }
    }
    return section(dc, &p);
}

static int depth_of(HBITMAP b)
{
    BITMAP info;
    if (!b || !GetObject(b, sizeof(info), &info))
        return -1;
    return info.bmBitsPixel * info.bmPlanes;
}

static int compat_depth(HDC dc)
{
    HBITMAP b = CreateCompatibleBitmap(dc, 8, 8);
    int d = depth_of(b);
    if (b)
        DeleteObject(b);
    return d;
}

static int set(HDC dc, HBITMAP image, UINT start, UINT lines)
{
    return SetDIBits(dc, image, start, lines, (void HUGEP *)bits, (BITMAPINFO FAR *)&dib,
                     DIB_RGB_COLORS);
}

/* ---- colors ---- */
static void colors(void)
{
    static const char *const kinds[5] = {"rle8", "rle4", "rgb8", "rgb4", "rgb1"};
    static const unsigned used[5] = {256, 16, 256, 16, 2};
#ifdef SPLIT_TABLES
    static const int tables[] = {RED_GREY, GREY_RED, BLUE_LIME, LIME_BLUE, RED_BLUE, BLUE_RED};
#elif defined(MORE_TABLES)
    static const int tables[] = {WHITE_BLACK, RANDOM_SWAPPED, SILVER_DARK, DARK_SILVER,
                                 WHITE_NAVY,  GREEN_BLUE,     BLUE_GREEN,  RED_GREEN,
                                 GREEN_RED,   DIM_RED_GREEN,  GREEN_DIM_RED};
#else
    static const int tables[] = {BLACK_WHITE, RANDOM, WHITE_BLACK};
#endif
    const int count = (int)(sizeof(tables) / sizeof(tables[0]));
    char line[400];
    int k, t, r;
    unsigned i, n;
    for (k = 0; k < 5; ++k) {
        long sum;
        n = used[k];
        for (t = -1; t < count; ++t) {
            /* RLE codes into a section leave it making 1-bit bitmaps. */
            HDC dc = CreateDC("DISPLAY", NULL, NULL, NULL);
            HBITMAP image = target(dc, t < 0 ? 0 : 1, t < 0 ? 0 : tables[t], 256, 1);
            HBITMAP old;
            COLORREF zero = 0, one = 0xFFFFFFL;
            HPB p = bits;
            if (!image) {
                say("colors: no section\r\n");
                DeleteDC(dc);
                continue;
            }
            header(&dib, 256, 1, k == 0 || k == 2 ? 8 : k == 4 ? 1 : 4,
                   k == 0 ? BI_RLE8 : k == 1 ? BI_RLE4 : BI_RGB);
            dib.header.biClrUsed = n;
            seed = 2024 + k;
            for (i = 0; i < 256; ++i) {
                unsigned a = rnd() & 255, b = rnd() & 255, c = rnd() & 255;
                color(&dib.colors[i], a, b, c);
            }
            for (i = 0; i < 256; ++i) {
                unsigned v = i % n;
                switch (k) {
                case 0: *p++ = 1; *p++ = (BYTE)v; break;
                case 1: *p++ = 1; *p++ = (BYTE)(v * 17); break;
                case 2: *p++ = (BYTE)v; break;
                case 3: if (i % 2 == 0) *p++ = (BYTE)(v << 4 | (v + 1) % n); break;
                default: if (i % 8 == 0) *p++ = 0x55; break;
                }
            }
            if (k < 2) {
                *p++ = 0;
                *p++ = 1;
                dib.header.biSizeImage = (DWORD)(p - bits);
            }
            r = set(dc, image, 0, 1);
            if (t >= 0) {
                zero = RGB(table.colors[0].rgbRed, table.colors[0].rgbGreen,
                           table.colors[0].rgbBlue);
                one = RGB(table.colors[1].rgbRed, table.colors[1].rgbGreen,
                          table.colors[1].rgbBlue);
            }
            sprintf(line, "colors: %s into %s %s returned=%d entry0=%06lx entry1=%06lx\r\n",
                    kinds[k], t < 0 ? "mono" : "section1", t < 0 ? "" : table_names[tables[t]], r,
                    zero, one);
            say(line);
            old = SelectObject(memory, image);
            /* Each color as rrggbb, then the entry it got. */
            for (i = 0, sum = 0; i < n; ++i) {
                COLORREF c = GetPixel(memory, i, 0) & 0xFFFFFFL;
                RGBQUAD *q = &dib.colors[i];
                sum += sprintf(line + sum, " %02x%02x%02x:%c", q->rgbRed, q->rgbGreen, q->rgbBlue,
                               c == one ? '1' : c == zero ? '0' : '?');
                if (i % 16 == 15 || i == n - 1) {
                    strcpy(line + sum, "\r\n");
                    say(line);
                    sum = 0;
                }
            }
            SelectObject(memory, old);
            DeleteObject(image);
            DeleteDC(dc);
        }
    }
}

/* ---- blits ---- */
#ifndef BI_BITFIELDS
#define BI_BITFIELDS 3L
#endif
#define BW 128
#define BH 32
static const char *const formats[4] = {"rgb16 5:5:5", "rgb16 5:6:5", "rgb24", "rgb32"};

static unsigned long pixel_rgb(int format, int i)
{
    BYTE *p = (BYTE *)bits + (long)i * (format < 2 ? 2 : format + 1);
    if (format < 2)
        return (unsigned long)p[0] | (unsigned long)p[1] << 8;
    return (unsigned long)p[2] << 16 | (unsigned long)p[1] << 8 | p[0];
}

static void blit_source(int format)
{
    int i;
    BYTE *p = bits;
    unsigned bpp = format < 2 ? 16 : format == 2 ? 24 : 32;
    header(&dib, BW, BH, bpp, format == 1 ? BI_BITFIELDS : BI_RGB);
    memset(dib.colors, 0, sizeof(dib.colors));
    if (format == 1) {
        DWORD *m = (DWORD *)dib.colors;
        m[0] = 0xF800;
        m[1] = 0x07E0;
        m[2] = 0x001F;
    }
    seed = 4711;
    for (i = 0; i < BW * BH; ++i) {
        unsigned r = rnd() & 255, g = rnd() & 255, b = rnd() & 255;
        if (format < 2) {
            unsigned v = format ? (r >> 3) << 11 | (g >> 2) << 5 | b >> 3
                                : (r >> 3) << 10 | (g >> 3) << 5 | b >> 3;
            *p++ = (BYTE)v;
            *p++ = (BYTE)(v >> 8);
        } else {
            *p++ = (BYTE)b;
            *p++ = (BYTE)g;
            *p++ = (BYTE)r;
            if (format == 3)
                *p++ = 0;
        }
    }
}

#ifndef _WIN32
/* Win16 has no GdiFlush or DIBSECTION: SetDIBits of 16-, 24- and
   32-bit bits into 1-bit sections, the first 64 pixels' entries read
   back by GetPixel, as blits' SetDIBits listings. */
static void deep(void)
{
#ifdef SPLIT_TABLES
    static const int tables[] = {RED_GREY, GREY_RED, BLUE_LIME, LIME_BLUE, RED_BLUE, BLUE_RED};
#elif defined(MORE_TABLES)
    static const int tables[] = {WHITE_BLACK, RANDOM_SWAPPED, SILVER_DARK, DARK_SILVER,
                                 WHITE_NAVY,  GREEN_BLUE,     BLUE_GREEN,  RED_GREEN,
                                 GREEN_RED,   DIM_RED_GREEN,  GREEN_DIM_RED};
#else
    static const int tables[] = {BLACK_WHITE, RANDOM};
#endif
    char line[300];
    int t, f, i, w, r;
    for (t = 0; t < (int)(sizeof(tables) / sizeof(tables[0])); ++t)
        for (f = 0; f < 4; ++f) {
            HDC dc = CreateDC("DISPLAY", NULL, NULL, NULL);
            HBITMAP image = target(dc, 1, tables[t], BW, BH), old;
            COLORREF zero, one;
            blit_source(f);
            r = image ? set(dc, image, 0, BH) : -1;
            zero = RGB(table.colors[0].rgbRed, table.colors[0].rgbGreen, table.colors[0].rgbBlue);
            one = RGB(table.colors[1].rgbRed, table.colors[1].rgbGreen, table.colors[1].rgbBlue);
            sprintf(line, "deep: returned=%d\r\n", r);
            say(line);
            sprintf(line, "blits: %s, SetDIBits, section1 %s:\r\n", formats[f],
                    table_names[tables[t]]);
            say(line);
            if (image) {
                old = SelectObject(memory, image);
                for (i = 0, w = 0; i < 64; ++i) {
                    COLORREF c = GetPixel(memory, i % BW, BH - 1 - i / BW) & 0xFFFFFFL;
                    w += sprintf(line + w, " %06lx:%02x", pixel_rgb(f, i),
                                 c == one ? 1 : c == zero ? 0 : 0xEE);
                    if (i % 16 == 15) {
                        strcpy(line + w, "\r\n");
                        say(line);
                        w = 0;
                    }
                }
                SelectObject(memory, old);
                DeleteObject(image);
            }
            DeleteDC(dc);
        }
}
#else
static int got(const BYTE *p, unsigned bpp, int i)
{
    int x = i % BW, y = i / BW;
    BYTE v = p[y * (int)(BW * bpp / 8) + x * (int)bpp / 8];
    return bpp == 8 ? v : bpp == 4 ? (x & 1 ? v & 15 : v >> 4) : v >> (7 - x % 8) & 1;
}

static void blits(void)
{
#ifdef SPLIT_TABLES
    static const struct { unsigned bpp; int which; } targets[] = {
        {1, RED_GREY},  {1, GREY_RED}, {1, BLUE_LIME},
        {1, LIME_BLUE}, {1, RED_BLUE}, {1, BLUE_RED}};
#elif defined(MORE_TABLES)
    static const struct { unsigned bpp; int which; } targets[] = {
        {1, WHITE_BLACK}, {1, RANDOM_SWAPPED}, {1, SILVER_DARK}, {1, DARK_SILVER},
        {1, WHITE_NAVY},  {1, GREEN_BLUE},     {1, BLUE_GREEN},  {1, RED_GREEN},
        {1, GREEN_RED},   {1, DIM_RED_GREEN},  {1, GREEN_DIM_RED}};
#else
    static const struct { unsigned bpp; int which; } targets[] = {
        {1, BLACK_WHITE}, {1, RANDOM}, {4, RANDOM}, {8, RANDOM}, {8, GREY}};
#endif
    static const char *const ways[5] = {"BitBlt from a section", "StretchBlt from a section",
                                        "StretchDIBits", "SetDIBitsToDevice",
                                        "BitBlt from a display bitmap"};
    static BYTE reference[BW * BH];
    char line[300];
    int t, f, w, i;
    HDC other = CreateCompatibleDC(screen);
    for (t = 0; t < (int)(sizeof(targets) / sizeof(targets[0])); ++t) {
        for (f = 0; f < 4; ++f) {
            HBITMAP image, from, ddb, old, other_old;
            void *fp;
            BYTE *p;
            DIBSECTION ds;
            blit_source(f);
            image = target(screen, (int)targets[t].bpp, targets[t].which, BW, BH);
            GetObject(image, sizeof(ds), &ds);
            p = (BYTE *)ds.dsBm.bmBits;
            set(screen, image, 0, BH);
            GdiFlush();
            for (i = 0; i < BW * BH; ++i)
                reference[i] = (BYTE)got(p, targets[t].bpp, i);
            /* The first 64 pixels' values and entries, to check these by. */
            sprintf(line, "blits: %s, SetDIBits, section%u %s:\r\n", formats[f], targets[t].bpp,
                    table_names[targets[t].which]);
            say(line);
            for (i = 0, w = 0; i < 64; ++i) {
                w += sprintf(line + w, " %06lx:%02x", pixel_rgb(f, i), reference[i]);
                if (i % 16 == 15) {
                    strcpy(line + w, "\r\n");
                    say(line);
                    w = 0;
                }
            }
            from = CreateDIBSection(screen, (BITMAPINFO *)&dib, DIB_RGB_COLORS, &fp, NULL, 0);
            memcpy(fp, bits, (size_t)BW * BH * dib.header.biBitCount / 8);
            ddb = CreateCompatibleBitmap(screen, BW, BH);
            set(screen, ddb, 0, BH);
            old = SelectObject(memory, image);
            for (w = 0; w < 5; ++w) {
                int wrong = 0, shown = 0;
                /* An 8-bit display's bitmap has the system's colors. */
                if (w == 4 && GetDeviceCaps(screen, BITSPIXEL) == 8)
                    continue;
                memset(p, 0, (size_t)BW * BH * targets[t].bpp / 8);
                other_old = SelectObject(other, w == 4 ? ddb : from);
                switch (w) {
                case 1:
                    StretchBlt(memory, 0, 0, BW, BH, other, 0, 0, BW, BH, SRCCOPY);
                    break;
                case 2:
                    StretchDIBits(memory, 0, 0, BW, BH, 0, 0, BW, BH, bits, (BITMAPINFO *)&dib,
                                  DIB_RGB_COLORS, SRCCOPY);
                    break;
                case 3:
                    SetDIBitsToDevice(memory, 0, 0, BW, BH, 0, 0, 0, BH, bits, (BITMAPINFO *)&dib,
                                      DIB_RGB_COLORS);
                    break;
                default:
                    BitBlt(memory, 0, 0, BW, BH, other, 0, 0, SRCCOPY);
                    break;
                }
                GdiFlush();
                SelectObject(other, other_old);
                for (i = 0; i < BW * BH; ++i)
                    wrong += got(p, targets[t].bpp, i) != reference[i];
                sprintf(line,
                        "blits: %s, %s (%d bits), section%u %s: %d of %d differ from "
                        "SetDIBits\r\n",
                        formats[f], ways[w], w == 4 ? depth_of(ddb) : dib.header.biBitCount,
                        targets[t].bpp, table_names[targets[t].which], wrong, BW * BH);
                say(line);
                for (i = 0; i < BW * BH && shown < 48; ++i)
                    if (got(p, targets[t].bpp, i) != reference[i]) {
                        sprintf(line, "  x=%d value %06lx got %d, SetDIBits %d\r\n", i % BW,
                                pixel_rgb(f, i), got(p, targets[t].bpp, i), reference[i]);
                        say(line);
                        ++shown;
                    }
            }
            if (f == 1 && targets[t].bpp == 1) {
                /* 5:6:5 goes by whether a pixel is even or odd: in the
                   source or the target? One row, from x and to x 0 or 1. */
                static const char *const offs[3] = {"BitBlt", "StretchDIBits",
                                                    "BitBlt from a display bitmap"};
                int v, sx, dx, n;
                for (v = 0; v < 3; ++v)
                    for (sx = 0; sx < 2; ++sx)
                        for (dx = 0; dx < 2; ++dx) {
                            memset(p, 0, (size_t)BW * BH / 8);
                            other_old = SelectObject(other, v == 2 ? ddb : from);
                            if (v == 1)
                                StretchDIBits(memory, dx, 0, BW - 2, BH, sx, 0, BW - 2, BH, bits,
                                              (BITMAPINFO *)&dib, DIB_RGB_COLORS, SRCCOPY);
                            else
                                BitBlt(memory, dx, 0, BW - 2, BH, other, sx, 0, SRCCOPY);
                            GdiFlush();
                            SelectObject(other, other_old);
                            n = sprintf(line, "offsets: %s (%d bits) from %d to %d, value:entry",
                                        offs[v], v == 2 ? depth_of(ddb) : 16, sx, dx);
                            for (i = 0; i < 126; ++i) {
                                n += sprintf(line + n, " %04lx:%d", pixel_rgb(f, i + sx),
                                             got(p, 1, i + dx));
                                if (i % 32 == 31 || i == 125) {
                                    strcpy(line + n, "\r\n");
                                    say(line);
                                    n = sprintf(line, " ");
                                }
                            }
                        }
            }
            SelectObject(memory, old);
            DeleteObject(image);
            DeleteObject(from);
            DeleteObject(ddb);
        }
    }
    DeleteDC(other);
}
#endif

/* ---- rows ---- */
enum { RLE8, RLE4, RGB8, RGB8_TD, RGB24 };
static const char *const kinds[5] = {"rle8", "rle4", "rgb8", "rgb8td", "rgb24"};

/* A DIB of W x H whose row r from the first in memory is of color
   r % 7 + 8; 24-bit ones have the table's colors. Beside the bits lies
   color 3. */
static void make(int kind)
{
    unsigned i, row, x;
    HPB p = bits;
    for (i = 0; i < 256; ++i)
        color(&dib.colors[i], i * 36 & 255, i * 80 & 255, i * 200 & 255);
    color(&dib.colors[0], 0, 0, 0);
    color(&dib.colors[1], 255, 255, 255);
    color(&dib.colors[3], 0, 0, 255);
    header(&dib, W, kind == RGB8_TD ? -H : H, kind == RLE4 ? 4 : kind == RGB24 ? 24 : 8,
           kind == RLE8 ? BI_RLE8 : kind == RLE4 ? BI_RLE4 : BI_RGB);
    if (kind == RLE4)
        dib.header.biClrUsed = 16;
    for (row = 0; row < H; ++row) {
        unsigned c = row % 7 + 8;
        if (kind == RLE8 || kind == RLE4) {
            *p++ = W;
            *p++ = (BYTE)(kind == RLE8 ? c : c * 17);
            *p++ = 0;
            *p++ = 0;
        } else {
            for (x = 0; x < W; ++x) {
                if (kind == RGB24) {
                    *p++ = dib.colors[c].rgbBlue;
                    *p++ = dib.colors[c].rgbGreen;
                    *p++ = dib.colors[c].rgbRed;
                } else {
                    *p++ = (BYTE)c;
                }
            }
        }
    }
    if (kind == RLE8 || kind == RLE4) {
        *p++ = 0;
        *p++ = 1;
    }
    dib.header.biSizeImage = (DWORD)(p - bits);
    /* What the last case left after these. */
    while (p < bits + ROOM)
        *p++ = 3;
}

static void fill(HBITMAP image, int w, int h)
{
    HBITMAP old = SelectObject(memory, image);
    PatBlt(memory, 0, 0, w, h, WHITENESS);
    SelectObject(memory, old);
}

/* Each row of `image` at column 5: '.' as it was, white; else the first
   of the DIB's rows of its color, 'a' to 'g', 'p' for the color beside
   the bits, '?' another. */
static void rows(HBITMAP image, int h)
{
    char line[200];
    HBITMAP old = SelectObject(memory, image);
    static COLORREF want[8];
    int y, k, n = sprintf(line, "  rows:");
    for (k = 0; k < 8; ++k) {
        RGBQUAD *q = &dib.colors[k < 7 ? k + 8 : 3];
        want[k] = RGB(q->rgbRed, q->rgbGreen, q->rgbBlue);
    }
    for (y = 0; y < h && n < 180; ++y) {
        COLORREF c = GetPixel(memory, 5, y) & 0xFFFFFFL;
        long best = 0x7FFFFFFFL;
        int at = -1;
        if (c != 0xFFFFFFL)
            for (k = 0; k < 8; ++k) {
                long r = (long)GetRValue(c) - GetRValue(want[k]);
                long g = (long)GetGValue(c) - GetGValue(want[k]);
                long b = (long)GetBValue(c) - GetBValue(want[k]);
                long d = r * r + g * g + b * b;
                if (d < best) {
                    best = d;
                    at = k;
                }
            }
        line[n++] = (char)(at < 0 ? '.' : best > 12000 ? '?' : at == 7 ? 'p' : 'a' + at);
    }
    SelectObject(memory, old);
    strcpy(line + n, "\r\n");
    say(line);
}

#ifdef _WIN32
/* ---- errors ---- */
static void errors(void)
{
    static const struct {
        const char *name;
        int kind, bpp, w, h;
        UINT start, lines;
    } cases[] = {
        {"as it should be", RGB8, -1, W, H, 0, H},
        {"0 lines", RGB8, -1, W, H, 0, 0},
        {"narrower", RGB8, -1, W - 8, H, 0, H},
        {"wider", RGB8, -1, W + 8, H, 0, H},
        {"shorter", RGB8, -1, W, H - 8, 0, H},
        {"start past", RGB8, -1, W, H, H, H},
        {"0x8000 lines", RGB8, -1, W, H, 0, 0x8000},
        {"bitmap of 16 or 8 bits", RGB8, -2, W, H, 0, H},
        {"RLE8, as it should be", RLE8, -1, W, H, 0, H},
        {"RLE8, 0 lines", RLE8, -1, W, H, 0, 0},
        {"RLE8, narrower", RLE8, -1, W - 8, H, 0, H},
        {"RLE8, shorter", RLE8, -1, W, H - 8, 0, H},
        {"RLE8, start past", RLE8, -1, W, H, H, H},
        {"RLE8, 0x8000 lines", RLE8, -1, W, H, 0, 0x8000},
        {"RLE8, bitmap of 16 or 8 bits", RLE8, -2, W, H, 0, H},
        {"RLE8, 0x9000 lines", RLE8, -1, W, H, 0, 0x9000},
        {"RLE8, 0xFFFF lines", RLE8, -1, W, H, 0, 0xFFFF},
        {"RLE8, start 1", RLE8, -1, W, H, 1, H},
        {"top-down, start 5, 0xFFFF lines", RGB8_TD, -1, W, H, 5, 0xFFFF},
        {"mono", RGB8, 0, W, H, 0, H},
        {"mono, narrower", RGB8, 0, W - 8, H, 0, H},
        {"mono, shorter", RGB8, 0, W, H - 8, 0, H},
        {"mono, RLE8, as it should be", RLE8, 0, W, H, 0, H},
        {"mono, RLE8, 0x8000 lines", RLE8, 0, W, H, 0, 0x8000},
        {"mono, RLE8, start 1", RLE8, 0, W, H, 1, H},
        {"section1, RLE8, as it should be", RLE8, 1, W, H, 0, H},
        {"section1, RLE8, 0x8000 lines", RLE8, 1, W, H, 0, 0x8000},
        {"section1, RLE8, start 1", RLE8, 1, W, H, 1, H},
        {"section8, shorter", RGB8, 8, W, H - 8, 0, H},
        {"section24, start past", RGB24, 24, W, H, H, H},
        {"top-down, start past", RGB8_TD, -1, W, H, H, H},
    };
    char line[200];
    int i, r;
    DWORD e;
    HBITMAP b;
    for (i = 0; i < (int)(sizeof(cases) / sizeof(cases[0])); ++i) {
        HDC dc = CreateDC("DISPLAY", NULL, NULL, NULL);
        b = cases[i].bpp == -2
                ? CreateBitmap(W, H, 1, GetDeviceCaps(screen, BITSPIXEL) == 8 ? 16 : 8, NULL)
                : target(dc, cases[i].bpp, cases[i].bpp == 1 ? BLACK_WHITE : GREY, cases[i].w,
                         cases[i].h);
        make(cases[i].kind);
        SetLastError(0);
        r = set(dc, b, cases[i].start, cases[i].lines);
        e = GetLastError();
        sprintf(line, "errors: %s: returned=%d error=%lu\r\n", cases[i].name, r, e);
        say(line);
        DeleteObject(b);
        DeleteDC(dc);
    }
    make(RGB8);
    b = CreateCompatibleBitmap(screen, W, H);
    SetLastError(0);
    r = set(NULL, b, 0, H);
    e = GetLastError();
    sprintf(line, "errors: no DC: returned=%d error=%lu\r\n", r, e);
    say(line);
    SetLastError(0);
    r = set(screen, NULL, 0, H);
    e = GetLastError();
    sprintf(line, "errors: no bitmap: returned=%d error=%lu\r\n", r, e);
    say(line);
    DeleteObject(b);
    SetLastError(0);
    b = CreateDIBitmap(NULL, &dib.header, CBM_INIT, bits, (BITMAPINFO *)&dib, DIB_RGB_COLORS);
    e = GetLastError();
    sprintf(line, "errors: CreateDIBitmap without a DC: made=%d error=%lu\r\n", b != 0, e);
    say(line);
}
#endif

/* ---- marks ---- */
static void mark_case(const char *name, int kind, int bpp, int w, int h, UINT start, UINT lines)
{
    char line[200];
    HDC dc = CreateDC("DISPLAY", NULL, NULL, NULL);
    HBITMAP image = target(dc, bpp, bpp == 1 ? BLACK_WHITE : GREY, w, h);
    int before = compat_depth(dc), r;
    if (!image) {
        say("marks: no bitmap\r\n");
        DeleteDC(dc);
        return;
    }
    make(kind);
    r = set(dc, image, start, lines);
    sprintf(line, "marks: %s %s: returned=%d compat before=%d after=%d\r\n", kinds[kind], name, r,
            before, compat_depth(dc));
    say(line);
    DeleteObject(image);
    DeleteDC(dc);
}

#ifdef MORE_ERRORS
/* The last error and the DC's mark of the cases errors() and marks()
   leave out: RLE codes of no size (biSizeImage 0), a bitmap wider,
   shorter or taller than the DIB, no BITMAPINFO, and CreateDIBitmap's
   other failures. */
static void more_errors(void)
{
    static const struct {
        const char *name;
        int kind, bpp, w, h, no_size;
    } cases[] = {
        {"RLE8, no size", RLE8, -1, W, H, 1},
        {"RLE4, no size", RLE4, -1, W, H, 1},
        {"mono, RLE8, no size", RLE8, 0, W, H, 1},
        {"section1, RLE8, no size", RLE8, 1, W, H, 1},
        {"section1, RLE8, wider", RLE8, 1, W + 8, H, 0},
        {"section1, RLE8, shorter", RLE8, 1, W, H - 8, 0},
        {"section1, RLE8, taller", RLE8, 1, W, H + 8, 0},
        {"section1, RLE4, no size", RLE4, 1, W, H, 1},
        {"section1, RLE4, wider", RLE4, 1, W + 8, H, 0},
        {"section1, RLE4, shorter", RLE4, 1, W, H - 8, 0},
        {"section1, RLE4, taller", RLE4, 1, W, H + 8, 0},
    };
    char line[200];
    int i, r, before;
    DWORD e;
    HBITMAP b;
    HDC dc;
    for (i = 0; i < (int)(sizeof(cases) / sizeof(cases[0])); ++i) {
        dc = CreateDC("DISPLAY", NULL, NULL, NULL);
        b = target(dc, cases[i].bpp, cases[i].bpp == 1 ? BLACK_WHITE : GREY, cases[i].w,
                   cases[i].h);
        before = compat_depth(dc);
        make(cases[i].kind);
        if (cases[i].no_size)
            dib.header.biSizeImage = 0;
        SetLastError(0);
        r = set(dc, b, 0, H);
        e = GetLastError();
        sprintf(line, "more: %s: returned=%d error=%lu compat before=%d after=%d\r\n",
                cases[i].name, r, e, before, compat_depth(dc));
        say(line);
        DeleteObject(b);
        DeleteDC(dc);
    }
    make(RGB8);
    b = CreateCompatibleBitmap(screen, W, H);
    SetLastError(0);
    r = SetDIBits(screen, b, 0, H, bits, NULL, DIB_RGB_COLORS);
    e = GetLastError();
    sprintf(line, "more: no BITMAPINFO: returned=%d error=%lu\r\n", r, e);
    say(line);
    DeleteObject(b);
    {
        static const struct {
            const char *name;
            int kind, no_header, no_size, w;
            DWORD init;
        } made[] = {
            {"CreateDIBitmap, no header", RGB8, 1, 0, W, CBM_INIT},
            {"CreateDIBitmap, no header, empty", RGB8, 1, 0, W, 0},
            {"CreateDIBitmap, 0x8000 wide", RGB8, 0, 0, 0x8000, 0},
            {"CreateDIBitmap, RLE8 of no size", RLE8, 0, 1, W, CBM_INIT},
            {"CreateDIBitmap, RLE8 of no size, empty", RLE8, 0, 1, W, 0},
        };
        for (i = 0; i < (int)(sizeof(made) / sizeof(made[0])); ++i) {
            make(made[i].kind);
            if (made[i].no_size)
                dib.header.biSizeImage = 0;
            dib.header.biWidth = made[i].w;
            SetLastError(0);
            b = CreateDIBitmap(screen, made[i].no_header ? NULL : &dib.header, made[i].init,
                               bits, (BITMAPINFO *)&dib, DIB_RGB_COLORS);
            e = GetLastError();
            sprintf(line, "more: %s: made=%d error=%lu\r\n", made[i].name, b != 0, e);
            say(line);
            if (b)
                DeleteObject(b);
        }
    }
}
#endif

static LRESULT CALLBACK proc(HWND w, UINT m, WPARAM wp, LPARAM lp)
{
    return DefWindowProc(w, m, wp, lp);
}

static HWND window(const char *name, UINT style, int x)
{
    WNDCLASS wc;
    memset(&wc, 0, sizeof(wc));
    wc.style = style;
    wc.lpfnWndProc = proc;
    wc.hInstance = self;
    wc.hbrBackground = (HBRUSH)GetStockObject(BLACK_BRUSH);
    wc.lpszClassName = name;
    RegisterClass(&wc);
    return CreateWindow(name, name, WS_POPUP | WS_VISIBLE, x, 0, 100, 100, 0, 0, self, 0);
}

static void dc_line(const char *what, HDC dc)
{
    char line[160];
    sprintf(line, "marks: %s: dc=%lx compat=%d\r\n", what, (unsigned long)(UINT)dc,
            compat_depth(dc));
    say(line);
}

static void mark(HDC dc)
{
    HBITMAP image = target(dc, 1, BLACK_WHITE, W, H);
    if (!image)
        return;
    make(RLE8);
    set(dc, image, 0, H);
    DeleteObject(image);
}

static void marks(void)
{
    HWND a, b, own;
    HDC dc, dc2;
    PAINTSTRUCT ps;
    int i, k;
    for (k = RLE8; k <= RLE4; ++k) {
        mark_case("into section1", k, 1, W, H, 0, H);
        mark_case("into section1, 0 lines", k, 1, W, H, 0, 0);
#ifdef _WIN32
        /* A Win16 program ended in it (#4365). */
        mark_case("into section1, 1 line", k, 1, W, H, 0, 1);
#endif
        mark_case("into section1, start past", k, 1, W, H, H, H);
        mark_case("into section1, narrower", k, 1, W - 8, H, 0, H);
        mark_case("into section1, 0x8000 lines", k, 1, W, H, 0, 0x8000);
#ifdef _WIN32
        mark_case("into section1, 0x9000 lines", k, 1, W, H, 0, 0x9000);
        mark_case("into section1, 0xFFFF lines", k, 1, W, H, 0, 0xFFFF);
        mark_case("into section1, start 1", k, 1, W, H, 1, H);
#endif
        mark_case("into mono", k, 0, W, H, 0, H);
        mark_case("into section4", k, 4, W, H, 0, H);
        mark_case("into section8", k, 8, W, H, 0, H);
    }
    mark_case("into section1", RGB8, 1, W, H, 0, H);
    mark_case("into section1", RGB24, 1, W, H, 0, H);

    a = window("GapsA", 0, 0);
    b = window("GapsB", 0, 120);
    own = window("GapsOwn", CS_OWNDC, 240);
    dc = GetDC(a);
    dc_line("GetDC(a)", dc);
    mark(dc);
    dc_line("GetDC(a), marked", dc);
    dc2 = GetDC(a);
    dc_line("a second GetDC(a) beside it", dc2);
    ReleaseDC(a, dc2);
    ReleaseDC(a, dc);
    for (i = 0; i < 3; ++i) {
        dc = GetDC(a);
        dc_line("released, GetDC(a)", dc);
        ReleaseDC(a, dc);
        dc = GetDC(b);
        dc_line("GetDC(b)", dc);
        ReleaseDC(b, dc);
        dc = GetWindowDC(a);
        dc_line("GetWindowDC(a)", dc);
        ReleaseDC(a, dc);
        dc = GetDC(NULL);
        dc_line("GetDC(NULL)", dc);
        ReleaseDC(NULL, dc);
        InvalidateRect(b, NULL, FALSE);
        dc = BeginPaint(b, &ps);
        dc_line("BeginPaint(b)", dc);
        EndPaint(b, &ps);
    }
    InvalidateRect(a, NULL, FALSE);
    dc = BeginPaint(a, &ps);
    mark(dc);
    dc_line("BeginPaint(a), marked", dc);
    EndPaint(a, &ps);
    dc = GetDC(b);
    dc_line("ended, GetDC(b)", dc);
    ReleaseDC(b, dc);
    dc = GetDC(own);
    dc_line("GetDC(own)", dc);
    mark(dc);
    ReleaseDC(own, dc);
    dc = GetDC(own);
    dc_line("marked, GetDC(own)", dc);
    ReleaseDC(own, dc);
    /* The screen's, with uploads between. */
    dc = GetDC(NULL);
    mark(dc);
    dc_line("GetDC(NULL), marked", dc);
    ReleaseDC(NULL, dc);
    for (i = 0; i < 24; ++i) {
        HBITMAP image;
        dc = GetDC(NULL);
        image = target(dc, i % 3 == 0 ? 8 : i % 3 == 1 ? 24 : 0, GREY, W - 8 * (i & 1), H);
        make(i % 4 == 3 ? RGB24 : RGB8_TD);
        set(dc, image, 0, H);
        if (image)
            DeleteObject(image);
        dc_line("GetDC(NULL) after an upload through it", dc);
        ReleaseDC(NULL, dc);
    }
    DestroyWindow(a);
    DestroyWindow(b);
    DestroyWindow(own);
}

/* ---- sizes ---- */
static void made(const char *name, HBITMAP b)
{
    char line[160];
    BITMAP info;
    memset(&info, 0, sizeof(info));
    if (b)
        GetObject(b, sizeof(info), &info);
    sprintf(line, "sizes: %s: made=%d %ldx%ld\r\n", name, b != 0, (long)info.bmWidth,
            (long)info.bmHeight);
    say(line);
    if (b)
        DeleteObject(b);
}

static void sizes(void)
{
    static const long past[6] = {0x7FFFL, 0x8000L, 0xFFFFL, 0x10000L, 0x10001L, 0x10028L};
    static const int depths[4] = {1, 8, 16, 24};
    char name[100], line[200];
    int i, way;
    for (i = 0; i < 6; ++i) {
        for (way = 0; way < 3; ++way) {
            header(&dib, way == 2 ? past[i] : 8, way == 0 ? past[i] : way == 1 ? -past[i] : 8, 8,
                   BI_RGB);
            sprintf(name, "CreateDIBitmap %ldx%ld", (long)dib.header.biWidth,
                    (long)dib.header.biHeight);
            made(name, CreateDIBitmap(screen, &dib.header, 0, NULL, (BITMAPINFO FAR *)&dib,
                                      DIB_RGB_COLORS));
        }
        for (way = 0; way < 2; ++way) {
            void FAR *p;
            HBITMAP b;
            header(&table, way ? past[i] : 8, way ? 8 : past[i], 8, BI_RGB);
#ifdef _WIN32
            SetLastError(0);
#endif
            b = section(screen, &p);
            sprintf(name, "CreateDIBSection %ldx%ld", (long)table.header.biWidth,
                    (long)table.header.biHeight);
#ifdef _WIN32
            sprintf(name + strlen(name), " error=%lu", GetLastError());
#endif
            made(name, b);
        }
    }
    made("CreateBitmap 8x0x8000", CreateBitmap(8, (int)0x8000, 1, 1, NULL));
    made("CreateCompatibleBitmap 8x0x8000", CreateCompatibleBitmap(screen, 8, (int)0x8000));
    /* Which bitmaps SetDIBits and a memory DC take. */
    for (i = 0; i < 4; ++i) {
        HBITMAP b = CreateBitmap(W, H, 1, depths[i], NULL);
        HGDIOBJ old;
        int r;
        make(RGB8);
        r = set(screen, b, 0, H);
        old = SelectObject(memory, b);
        sprintf(line, "sizes: CreateBitmap of %d bits: SetDIBits=%d selects=%d\r\n", depths[i], r,
                old != 0);
        say(line);
        if (old)
            SelectObject(memory, old);
        DeleteObject(b);
    }
#ifdef _WIN32
    {
        /* 0x10028 rows into the 8x40 bitmap that such a size makes,
           filled first: whether a call that fails sets anything. */
        HBITMAP b = CreateCompatibleBitmap(screen, 8, 0x10028);
        int r;
        make(RGB8);
        header(&dib, 8, 0x10028, 8, BI_RGB);
        fill(b, 8, 40);
        SetLastError(0);
        r = set(screen, b, 0, 0x10028);
        sprintf(line, "sizes: 0x10028 rows into 8x40, filled first: returned=%d error=%lu\r\n", r,
                GetLastError());
        say(line);
        rows(b, 40);
        DeleteObject(b);
    }
#endif
}

/* ---- few ---- */
static void few(void)
{
    static const UINT counts[7] = {0, 1, 2, 3, 20, H - 1, H + 1};
    int k, t, c;
    for (k = RLE8; k <= RLE4; ++k)
        for (t = 0; t < 2; ++t)
            for (c = 0; c < 7; ++c) {
                char line[160];
                HDC dc = CreateDC("DISPLAY", NULL, NULL, NULL);
                HBITMAP image = target(dc, t, BLACK_WHITE, W, H);
                int r, y, n;
                HBITMAP old;
                if (!image) {
                    DeleteDC(dc);
                    continue;
                }
                fill(image, W, H);
                make(k);
                /* Every row black. */
                for (y = 8; y < 16; ++y)
                    color(&dib.colors[y], 0, 0, 0);
                r = set(dc, image, 0, counts[c]);
                n = sprintf(line, "few: %s into %s lines=%u returned=%d compat=%d rows:", kinds[k],
                            t ? "section1" : "mono", counts[c], r, compat_depth(dc));
                old = SelectObject(memory, image);
                for (y = 0; y < H; ++y)
                    line[n++] = GetPixel(memory, 5, y) & 0xFFFFFFL ? '.' : 'b';
                SelectObject(memory, old);
                strcpy(line + n, "\r\n");
                say(line);
                DeleteObject(image);
                DeleteDC(dc);
            }
}

#ifdef ONE_TALL
#define ONE_MORE
#endif

#ifdef ONE_MORE
#define ONE_BIT
#endif

#ifdef ONE_BIT
/* ---- ONEBIT32.EXE ---- */
/* RLE codes of a `w` x `h` DIB, every row of `runs` runs of black, at
   `bits`, the bytes after them `tail`: their size. */
static DWORD black_codes(int rle4, int w, int h, int runs, int tail)
{
    HPB p = bits;
    int y, x;
    for (y = 0; y < 256; ++y)
        color(&dib.colors[y], 0, 0, 0);
    header(&dib, w, h, rle4 ? 4 : 8, rle4 ? BI_RLE4 : BI_RLE8);
    for (y = 0; y < h; ++y) {
        int left = w;
        for (x = 0; x < runs; ++x) {
            int take = left / (runs - x) > 255 ? 255 : left / (runs - x);
            *p++ = (BYTE)take;
            *p++ = 0;
            left -= take;
        }
        *p++ = 0;
        *p++ = 0;
    }
    *p++ = 0;
    *p++ = 1;
    dib.header.biSizeImage = (DWORD)(p - bits);
    while (p < bits + ROOM)
        *p++ = (BYTE)tail;
    return dib.header.biSizeImage;
}

/* The DIB's codes into a bitmap `w` x `th`, monochrome or a 1-bit
   section with `sectioned`: what SetDIBits returned, and in `set_rows`
   the bitmap's rows it made black. */
static int try_codes(int w, int th, UINT start, UINT lines, int sectioned, int *set_rows)
{
    HDC dc = CreateDC("DISPLAY", NULL, NULL, NULL);
    HBITMAP image = target(dc, sectioned, BLACK_WHITE, w, th), old;
    int r, x;
    fill(image, w, th);
    r = set(dc, image, start, lines);
    old = SelectObject(memory, image);
    for (x = 0, *set_rows = 0; x < th; ++x)
        *set_rows += !(GetPixel(memory, 0, x) & 0xFFFFFFL);
    SelectObject(memory, old);
    DeleteObject(image);
    DeleteDC(dc);
    return r;
}

#ifdef ONE_MORE
/* Each picture's line counts from 1 into bitmaps `th` rows tall (the
   DIB's height for 0): what it returned and the rows set, at each
   change, as one_bit's lines: listings. */
static void more_lines(int sectioned, int th)
{
    /* Widths of 12, 20, 24 and 40 have rows of 16-bit words, of bytes
       and of pixels in other ratios; 16 and 40 have DWORD rows other
       than word rows. */
    static const int sizes[7][2] = {{16, 16}, {24, 40}, {40, 40}, {12, 40},
                                    {20, 40}, {16, 40}, {8, 40}};
    char line[400];
    int i, k, r, rows_set;
    for (i = 0; i < 7; ++i)
        for (k = 0; k < 8; ++k) {
            const int *z = sizes[i];
            int runs = k & 2 ? (z[0] + 15) / 16 : (z[0] + 254) / 255;
            int tall = th ? th : z[1], lines, last = -2, n;
            DWORD size = black_codes(k & 1, z[0], z[1], runs, k & 4 ? 3 : 0);
            n = sprintf(line, "lines: %s %dx%d into %s %dx%d, %lu bytes, tail %d:",
                        k & 1 ? "rle4" : "rle8", z[0], z[1], sectioned ? "section1" : "mono",
                        z[0], tall, size, k & 4 ? 3 : 0);
            for (lines = 1; lines <= z[1] + 1; ++lines) {
                int want = lines > z[1] ? z[1] : lines, state;
                r = try_codes(z[0], tall, 0, lines, sectioned, &rows_set);
                state = r * 4 + (rows_set == 0 ? 0 : rows_set == want ? 1 : 2);
                if (state != last && n < 360)
                    n += sprintf(line + n, " %d:%d/%d", lines, r, rows_set);
                last = state;
            }
            strcpy(line + n, "\r\n");
            say(line);
        }
}
#endif

/* Whole pictures of each size, forward and then backward, then each
   size's line counts from 1: which set something, as first count,
   what it returned and the rows set, at each change. */
static void one_bit(void)
{
    static const int sizes[14][2] = {{1, 1},   {8, 8},   {32, 32}, {32, 40},  {64, 20},
                                     {64, 36}, {64, 40}, {64, 80}, {128, 40}, {192, 96},
                                     {256, 40}, {320, 200}, {416, 40}, {416, 158}};
    char line[400];
    int way, i, k, r, rows_set, tail;
    for (way = 0; way < 2; ++way)
        for (i = 0; i < 14; ++i)
            for (k = 0; k < 8; ++k) {
                const int *z = sizes[way ? 13 - i : i];
                int runs = k & 2 ? (z[0] + 15) / 16 : (z[0] + 254) / 255;
                DWORD size;
                tail = k & 4 ? 3 : 0;
                size = black_codes(k & 1, z[0], z[1], runs, tail);
                r = try_codes(z[0], z[1], 0, z[1], 0, &rows_set);
                sprintf(line, "whole: %s %dx%d, %lu bytes, tail %d: returned=%d rows=%d\r\n",
                        k & 1 ? "rle4" : "rle8", z[0], z[1], size, tail, r, rows_set);
                say(line);
            }
    for (i = 0; i < 14; ++i)
        for (k = 0; k < 8; ++k) {
            const int *z = sizes[i];
            int runs = k & 2 ? (z[0] + 15) / 16 : (z[0] + 254) / 255;
            int lines, last = -2, n;
            DWORD size;
            tail = k & 4 ? 3 : 0;
            size = black_codes(k & 1, z[0], z[1], runs, tail);
            n = sprintf(line, "lines: %s %dx%d, %lu bytes, tail %d:", k & 1 ? "rle4" : "rle8",
                        z[0], z[1], size, tail);
            for (lines = 1; lines <= z[1] + 1; ++lines) {
                int want = lines > z[1] ? z[1] : lines, state;
                r = try_codes(z[0], z[1], 0, lines, 0, &rows_set);
                state = r * 4 + (rows_set == 0 ? 0 : rows_set == want ? 1 : 2);
                if (state != last && n < 360)
                    n += sprintf(line + n, " %d:%d/%d", lines, r, rows_set);
                last = state;
            }
            strcpy(line + n, "\r\n");
            say(line);
            r = try_codes(z[0], z[1], 0, z[1], 0, &rows_set);
            sprintf(line, "  whole again: returned=%d rows=%d\r\n", r, rows_set);
            say(line);
        }
}
#endif

/* ---- wide ---- */
static void one(int kind, int bpp, UINT start, UINT lines)
{
    char line[200];
    HBITMAP image = target(screen, bpp, GREY, W, H);
    int r;
    if (!image) {
        say("wide: no bitmap\r\n");
        return;
    }
    fill(image, W, H);
    make(kind);
    sprintf(line, "wide: %s into %s%d start=%u lines=%u", kinds[kind],
            bpp < 0 ? "display" : "section", bpp < 0 ? 0 : bpp, start, lines);
    say(line);
    r = set(screen, image, start, lines);
    sprintf(line, " returned=%d\r\n", r);
    say(line);
    rows(image, H);
    DeleteObject(image);
}

static void wide(void)
{
    static const UINT starts[5] = {0, 1, 5, 20, 39};
    static const UINT counts[5] = {0x8000, 0x9000, 0xFFF0, 0xFFFE, 0xFFFF};
    static const int targets[4] = {-1, 8, 16, 24};
    int t, s, c;
    /* RLE codes, then what may read past the bits: top-down, and
       uncompressed ones into sections. */
    one(RLE8, -1, 0, H);
    one(RGB8, -1, 0, H);
    one(RGB8_TD, -1, 0, H);
    for (t = 0; t < 4; ++t)
        for (s = 0; s < 5; ++s) {
            if (t && s != 0 && s != 2)
                continue;
            for (c = 0; c < 5; ++c)
                one(RLE8, targets[t], starts[s], counts[c]);
        }
#ifdef _WIN32
    for (s = 1; s < 5; ++s)
        for (c = 0; c < 5; ++c)
            one(RGB8_TD, -1, starts[s], counts[c]);
    for (t = 1; t < 4; ++t)
        for (c = 0; c < 5; ++c)
            one(RGB8, targets[t], 0, counts[c]);
    for (t = 1; t < 4; ++t)
        for (c = 2; c < 5; ++c)
            one(RGB8_TD, targets[t], 5, counts[c]);
#endif
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HGLOBAL mem;
    char line[160];
    DWORD i;
    (void)previous;
    (void)cmd;
    (void)show;
    self = instance;
    log_file = _lcreat("C:\\GAPS.LOG", 0);
    if (log_file == HFILE_ERROR)
        return 4;
    mem = GlobalAlloc(ALLOC_FLAGS, PAD * 2 + ROOM);
    around = mem ? (HPB)GlobalLock(mem) : 0;
    if (!around)
        return 5;
    for (i = 0; i < PAD * 2 + ROOM; ++i)
        around[i] = 3;
#ifdef _WIN32
    bits = around + PAD;
#else
    /* At the start of a segment. */
    bits = around + 0x10000L;
    make_section = (SECTION)GetProcAddress(GetModuleHandle("GDI"), "CreateDIBSection");
#endif
    screen = CreateDC("DISPLAY", NULL, NULL, NULL);
    memory = CreateCompatibleDC(screen);
    sprintf(line, "version=%08lx desktop bits=%d\r\n", GetVersion(),
            GetDeviceCaps(screen, BITSPIXEL) * GetDeviceCaps(screen, PLANES));
    say(line);
#ifdef ONE_TALL
    more_lines(1, 80);
    more_lines(0, 80);
    say("done\r\n");
    return 0;
#elif defined(ONE_MORE)
    more_lines(0, 0);
    more_lines(1, 0);
    more_lines(0, 80);
    more_lines(1, 80);
    say("done\r\n");
    return 0;
#elif defined(ONE_BIT)
    one_bit();
    say("done\r\n");
    return 0;
#elif defined(MORE_ERRORS)
    more_errors();
    say("done\r\n");
    return 0;
#else
    colors();
#ifdef _WIN32
    blits();
#else
    deep();
#endif
#ifdef MORE_TABLES
    say("done\r\n");
    return 0;
#endif
#ifdef _WIN32
    errors();
#endif
    sizes();
    marks();
    few();
    wide();
    say("done\r\n");
    return 0;
#endif
}
