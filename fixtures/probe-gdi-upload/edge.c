/* EDGE16.EXE and EDGE32.EXE: SetDIBits' cases the other probes leave
   open. Logs C:\EDGE.LOG.

   - Into a monochrome bitmap and (Win32) a 1-bit DIB section: RLE8,
     RLE4 and uncompressed 8-bit bits of both row orders at line counts
     past 0x7FFF, what it returns and the rows it sets.
   - Into those and (Win32) 8- and 24-bit DIB sections: bitmaps of
     another size than the DIB, and starts past its scan lines.
   - CreateDIBitmap on no DC: the bitmap's depth.
   - (Win32) After RLE codes into a 1-bit section through GetDC(NULL),
     which makes that DC's compatible bitmaps 1-bit: the depth of the
     bitmaps LoadBitmap and CreateDIBitmap make then, on that DC and
     after it is released.

   The probe's resources are load.rc's (genbmp.py). */
#include <windows.h>
#include <stdio.h>
#include <string.h>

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

static struct {
    BITMAPINFOHEADER header;
    RGBQUAD colors[256];
} dib;
static HPB bits;
static HFILE log_file;
static const char *log_name = "C:\\EDGE.LOG";
static HINSTANCE self;

/* The log is closed after each line, so that it keeps what came before
   a call that faults: a dialog then stops the program. */
static void say(const char *text)
{
    _lwrite(log_file, text, strlen(text));
    _lclose(log_file);
    log_file = _lopen(log_name, OF_WRITE);
    _llseek(log_file, 0, 2);
}

enum { RLE8, RLE4, RGB8, RGB8_TD, RGB24 };
static const char *const kinds[5] = {"rle8", "rle4", "rgb8", "rgb8td", "rgb24"};

/* Row r of the DIB, from its first in memory, is light (white in a
   monochrome bitmap) when r is odd, dark when even, in each format:
   colour 1 white and colour 0 black in a table that is a ramp
   otherwise. */
static void make(int kind)
{
    unsigned i, row, x;
    DWORD stride;
    HPB out = bits;
    memset(&dib, 0, sizeof(dib));
    dib.header.biSize = sizeof(dib.header);
    dib.header.biWidth = W;
    dib.header.biHeight = H;
    dib.header.biPlanes = 1;
    for (i = 0; i < 256; ++i) {
        dib.colors[i].rgbRed = (BYTE)i;
        dib.colors[i].rgbGreen = (BYTE)(i / 2);
        dib.colors[i].rgbBlue = (BYTE)(i / 4);
    }
    dib.colors[0].rgbRed = 0;
    dib.colors[1].rgbRed = dib.colors[1].rgbGreen = dib.colors[1].rgbBlue = 255;
    switch (kind) {
    case RLE8:
    case RLE4:
        dib.header.biBitCount = kind == RLE8 ? 8 : 4;
        dib.header.biCompression = kind == RLE8 ? BI_RLE8 : BI_RLE4;
        if (kind == RLE4)
            dib.header.biClrUsed = 16;
        for (row = 0; row < H; ++row) {
            *out++ = W;
            *out++ = (BYTE)(row & 1 ? (kind == RLE8 ? 1 : 0x11) : 0);
            *out++ = 0;
            *out++ = 0;
        }
        *out++ = 0;
        *out++ = 1;
        dib.header.biSizeImage = (DWORD)(out - bits);
        break;
    default:
        dib.header.biBitCount = kind == RGB24 ? 24 : 8;
        if (kind == RGB8_TD)
            dib.header.biHeight = -H;
        stride = ((DWORD)W * dib.header.biBitCount + 31) / 32 * 4;
        for (row = 0; row < H; ++row)
            for (x = 0; x < stride; ++x)
                *out++ = (BYTE)(kind == RGB24 ? (row & 1 ? 255 : 0) : (row & 1));
        dib.header.biSizeImage = stride * H;
        break;
    }
}

/* A 1-bit bitmap: CreateBitmap's, or (Win32, `section`) a DIB section
   of a black and white table, or of `bpp` bits. */
static HBITMAP target(HDC dc, int section, unsigned bpp, int bw, int bh)
{
#ifdef _WIN32
    if (section) {
        static struct {
            BITMAPINFOHEADER header;
            RGBQUAD colors[256];
        } one;
        void *pixels;
        unsigned k;
        memset(&one, 0, sizeof(one));
        one.header.biSize = sizeof(one.header);
        one.header.biWidth = bw;
        one.header.biHeight = bh;
        one.header.biPlanes = 1;
        one.header.biBitCount = (WORD)bpp;
        for (k = 0; k < 256; ++k)
            one.colors[k].rgbRed = one.colors[k].rgbGreen = one.colors[k].rgbBlue = (BYTE)k;
        one.colors[1].rgbRed = one.colors[1].rgbGreen = one.colors[1].rgbBlue = 255;
        return CreateDIBSection(dc, (BITMAPINFO *)&one, DIB_RGB_COLORS, &pixels, NULL, 0);
    }
#else
    (void)dc;
    (void)section;
    (void)bpp;
#endif
    return CreateBitmap(bw, bh, 1, 1, NULL);
}

static const char *target_name(int section, unsigned bpp)
{
    if (!section)
        return "mono";
    return bpp == 1 ? "section1" : bpp == 8 ? "section8" : "section24";
}

/* Each row of `image` at column 1, top first: w white, b black, other
   colours x. */
static void rows(HDC memory, HBITMAP image, int bh)
{
    char line[200];
    HBITMAP old = SelectObject(memory, image);
    int y, n = sprintf(line, "  rows:");
    for (y = 0; y < bh && n < 180; ++y) {
        COLORREF c = GetPixel(memory, 1, y) & 0xFFFFFFL;
        line[n++] = c == 0xFFFFFFL ? 'w' : c == 0 ? 'b' : 'x';
    }
    SelectObject(memory, old);
    strcpy(line + n, "\r\n");
    say(line);
}

/* Fill `image` white: a row SetDIBits leaves shows as that. */
static void fill(HDC memory, HBITMAP image, int bw, int bh)
{
    HBITMAP old = SelectObject(memory, image);
    PatBlt(memory, 0, 0, bw, bh, WHITENESS);
    SelectObject(memory, old);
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
    HBITMAP probe = CreateCompatibleBitmap(dc, 8, 8);
    int d = depth_of(probe);
    if (probe)
        DeleteObject(probe);
    return d;
}

/* A SetDIBits of `kind` into a fresh target of `bw` x `bh` through its
   own GetDC(NULL): what it returns and the rows it leaves. The case is
   logged before the call, so a log that ends with it shows the call
   faulted. */
static void one(HDC memory, int kind, int section, unsigned bpp, int bw, int bh, UINT start,
                UINT lines)
{
    HDC dc = GetDC(NULL);
    HBITMAP image = target(dc, section, bpp, bw, bh);
    int result;
    char line[200];
    if (!image) {
        sprintf(line, "%s into %s %dx%d: no bitmap\r\n", kinds[kind], target_name(section, bpp),
                bw, bh);
        say(line);
        ReleaseDC(NULL, dc);
        return;
    }
    fill(memory, image, bw, bh);
    make(kind);
    sprintf(line, "%s into %s bitmap=%dx%d start=%u lines=%u", kinds[kind],
            target_name(section, bpp), bw, bh, start, lines);
    say(line);
    result = SetDIBits(dc, image, start, lines, (void HUGEP *)bits, (BITMAPINFO FAR *)&dib,
                       DIB_RGB_COLORS);
    sprintf(line, " returned=%d dc_compat_bits=%d\r\n", result, compat_depth(dc));
    say(line);
    rows(memory, image, bh);
    ReleaseDC(NULL, dc);
    DeleteObject(image);
}

/* A case left out because a run faulted on it. */
static void skipped(int kind, int section, unsigned bpp, UINT start, UINT lines)
{
    char line[160];
    sprintf(line, "%s into %s start=%u lines=%u: left out, it faults\r\n", kinds[kind],
            target_name(section, bpp), start, lines);
    say(line);
}

static void report(const char *name, HBITMAP b)
{
    char line[120];
    sprintf(line, "  %s: bits=%d\r\n", name, depth_of(b));
    say(line);
    if (b)
        DeleteObject(b);
}

/* CreateDIBitmap of the 8-bit DIB on `dc`, with CBM_INIT or without. */
static HBITMAP create(HDC dc, int init)
{
    make(RGB8);
    return CreateDIBitmap(dc, &dib.header, init ? CBM_INIT : 0, (void HUGEP *)bits,
                          (BITMAPINFO FAR *)&dib, DIB_RGB_COLORS);
}

#ifdef _WIN32
static void made_bitmaps(HDC dc, const char *when)
{
    char line[120];
    sprintf(line, "%s: dc_compat_bits=%d\r\n", when, compat_depth(dc));
    say(line);
    report("LoadBitmap RGB8", LoadBitmap(self, "RGB8"));
    report("LoadBitmap RLE8", LoadBitmap(self, "RLE8"));
    report("CreateDIBitmap init", create(dc, 1));
    report("CreateDIBitmap empty", create(dc, 0));
}
#endif

#ifdef CLEAR
/* RLE8 codes into a fresh 1-bit section through `dc`, which leaves it
   making 1-bit compatible bitmaps. */
static void mark(HDC dc)
{
    HBITMAP s = target(dc, 1, 1, W, H);
    make(RLE8);
    SetDIBits(dc, s, 0, H, bits, (BITMAPINFO *)&dib, DIB_RGB_COLORS);
    DeleteObject(s);
}

/* CLEAR32.EXE: what clears that mark; what RLE codes from scans past 0
   set in 1-bit bitmaps and return, through a marked DC and a clean
   one; and the colours 24-bit bits get in an 8-bit section of a grey
   table. */
static void clear_probe(HDC screen, HDC memory)
{
    static const char *const names[5] = {"mono", "section1", "section8", "section24", "ddb"};
    static const int sect[5] = {0, 1, 1, 1, 0};
    static const unsigned bpp[5] = {1, 1, 8, 24, 0};
    static const int kinds4[4] = {RLE8, RGB8, RGB8_TD, RGB24};
    static const UINT starts[8] = {1, 2, 3, 5, 10, 38, 1, 1};
    static const UINT counts[8] = {H, H, H, H, H, H, H - 1, H + 1};
    char line[200];
    int t, k, w, d, st;

    /* A: one SetDIBits through a marked DC, and whether it is marked
       after. "ddb" is a bitmap compatible with the clean screen DC. */
    for (t = 0; t < 5; ++t)
        for (k = 0; k < 4; ++k)
            for (w = 0; w < 2; ++w) {
                HDC dc = GetDC(NULL);
                HBITMAP image;
                int before, after, r, bw = w ? W - 8 : W;
                mark(dc);
                before = compat_depth(dc);
                image = t == 4 ? CreateCompatibleBitmap(screen, bw, H)
                               : target(dc, sect[t], bpp[t], bw, H);
                make(kinds4[k]);
                sprintf(line, "clear: %s into %s %dx%d", kinds[kinds4[k]], names[t], bw, H);
                say(line);
                r = SetDIBits(dc, image, 0, H, bits, (BITMAPINFO *)&dib, DIB_RGB_COLORS);
                after = compat_depth(dc);
                sprintf(line, " returned=%d before=%d after=%d\r\n", r, before, after);
                say(line);
                DeleteObject(image);
                ReleaseDC(NULL, dc);
            }

    /* C: 24-bit bits into an 8-bit section of a grey table but for
       colour 1 white: GetPixel's colour and the index stored, of the
       top row (dark) and the next (light). */
    {
        DIBSECTION ds;
        HBITMAP image = target(screen, 1, 8, W, H);
        HBITMAP old;
        BYTE *p;
        int r;
        make(RGB24);
        r = SetDIBits(screen, image, 0, H, bits, (BITMAPINFO *)&dib, DIB_RGB_COLORS);
        GetObject(image, sizeof(ds), &ds);
        p = (BYTE *)ds.dsBm.bmBits;
        old = SelectObject(memory, image);
        sprintf(line, "rgb24 into section8: returned=%d top=%06lx index %u, next=%06lx index %u\r\n",
                r, GetPixel(memory, 1, 0) & 0xFFFFFFL, p[(H - 1) * W + 1],
                GetPixel(memory, 1, 1) & 0xFFFFFFL, p[(H - 2) * W + 1]);
        say(line);
        SelectObject(memory, old);
        DeleteObject(image);
    }
    /* B, last: RLE codes from scans past 0 into 1-bit bitmaps. From
       scan 2 into a monochrome bitmap they fault in Win32
       (clear-*-partial.txt), and the dialog stops the program. */
    for (d = 0; d < 2; ++d)
        for (t = 0; t < 2; ++t)
            for (k = RLE8; k <= RLE4; ++k)
                for (st = 0; st < 8; ++st) {
                    HDC dc = d ? screen : GetDC(NULL);
                    HBITMAP image;
                    int r;
                    if (!d)
                        mark(dc);
                    image = target(dc, sect[t], 1, W, H);
                    fill(memory, image, W, H);
                    make(k);
                    sprintf(line, "start: %s dc, %s into %s start=%u lines=%u", d ? "clean" : "marked",
                            kinds[k], names[t], starts[st], counts[st]);
                    say(line);
                    r = SetDIBits(dc, image, starts[st], counts[st], bits, (BITMAPINFO *)&dib,
                                  DIB_RGB_COLORS);
                    sprintf(line, " returned=%d dc_compat_bits=%d\r\n", r, compat_depth(dc));
                    say(line);
                    rows(memory, image, H);
                    DeleteObject(image);
                    if (!d)
                        ReleaseDC(NULL, dc);
                }

    say("done\r\n");
}
#endif

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    static const UINT big[7] = {H, 0x7FFF, 0x8000, 0x8001, 0x9000, 0xFFFE, 0xFFFF};
    static const int sizes[4][2] = {{W - 8, H}, {W + 8, H}, {W, H - 8}, {W, H + 8}};
    static const unsigned bpps[4] = {1, 1, 8, 24};
    static const int sections[4] = {0, 1, 1, 1};
    HDC screen, memory;
    HGLOBAL mem;
    int kind, t;
    unsigned i;
    char line[120];
    (void)previous;
    (void)cmd;
    (void)show;
    self = instance;
    log_file = _lcreat(log_name, 0);
    if (log_file == HFILE_ERROR)
        return 4;
    mem = GlobalAlloc(ALLOC_FLAGS, 16384);
    bits = mem ? (HPB)GlobalLock(mem) : 0;
    if (!bits)
        return 5;
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(screen);
#ifdef _WIN32
    say("interface=win32\r\n");
#else
    say("interface=win16\r\n");
#endif
    sprintf(line, "desktop bits=%d\r\n", GetDeviceCaps(screen, BITSPIXEL));
    say(line);
#ifdef CLEAR
    clear_probe(screen, memory);
    return 0;
#endif

    /* Bitmaps of another size. */
    for (t = 0; t < 4; ++t) {
#ifndef _WIN32
        if (sections[t])
            continue;
#endif
        for (kind = 0; kind < 5; ++kind)
            for (i = 0; i < 4; ++i)
                one(memory, kind, sections[t], bpps[t], sizes[i][0], sizes[i][1], 0, H);
    }

    say("no dc\r\n");
    report("CreateDIBitmap init", create(NULL, 1));
    report("CreateDIBitmap empty", create(NULL, 0));

#ifdef _WIN32
    /* LoadBitmap and CreateDIBitmap after RLE into a 1-bit section. */
    {
        HDC dc = GetDC(NULL), again;
        HBITMAP section;
        made_bitmaps(dc, "before");
        section = target(dc, 1, 1, W, H);
        make(RLE8);
        sprintf(line, "rle8 into section1 returned=%d\r\n",
                SetDIBits(dc, section, 0, H, bits, (BITMAPINFO *)&dib, DIB_RGB_COLORS));
        say(line);
        made_bitmaps(dc, "same dc");
        made_bitmaps(screen, "the first screen dc");
        ReleaseDC(NULL, dc);
        again = GetDC(NULL);
        made_bitmaps(again, again == dc ? "released, GetDC gave the same dc"
                                        : "released, GetDC gave another dc");
        ReleaseDC(NULL, again);
        DeleteObject(section);
    }
#endif

    /* Line counts past 0x7FFF into 1-bit bitmaps from scan 0. Win16
       leaves out uncompressed bits' from 0x9000, which end the program
       (README). */
    for (t = 0; t < 2; ++t) {
#ifndef _WIN32
        if (sections[t])
            continue;
#endif
        for (kind = 0; kind < 4; ++kind) {
            for (i = 0; i < 7; ++i) {
                /* Win16 faults on uncompressed bits of these into a
                   monochrome bitmap (rows-*-partial.txt), and Win32 did
                   into a 1-bit section, in a run whose log wasn't
                   kept. */
#ifdef _WIN32
                if (kind >= RGB8 && sections[t] && big[i] >= 0x9000) {
#else
                if (kind >= RGB8 && big[i] >= 0x9000) {
#endif
                    skipped(kind, sections[t], 1, 0, big[i]);
                    continue;
                }
                one(memory, kind, sections[t], 1, W, H, 0, big[i]);
            }
        }
    }

    /* Starts past scan 0, last, uncompressed bits first: RLE8 codes into
       a monochrome bitmap from the last scan line fault in GDI, and the
       dialog that shows stops the program. First the last scan line and
       past it, then 0xFFFF lines from scan 20 into 1-bit bitmaps. */
    for (t = 3; t >= 0; --t) {
#ifndef _WIN32
        if (sections[t])
            continue;
#endif
        for (kind = 4; kind >= 0; --kind) {
            one(memory, kind, sections[t], bpps[t], W, H, H, H);
#ifndef _WIN32
            /* Win16 faulted on RLE codes into a monochrome bitmap from
               the last scan line, in a run whose log wasn't kept, and
               from scan 20 (edge-*-w16-8-partial.txt). */
            if (kind <= RLE4) {
                skipped(kind, sections[t], bpps[t], H - 1, H);
                continue;
            }
#endif
            one(memory, kind, sections[t], bpps[t], W, H, H - 1, H);
        }
    }
    for (t = 1; t >= 0; --t) {
#ifndef _WIN32
        if (sections[t])
            continue;
#endif
        for (kind = 3; kind >= 0; --kind) {
#ifdef _WIN32
            /* Win32 faults on uncompressed bits of these into a 1-bit
               section, in a run whose log wasn't kept. */
            if (kind >= RGB8 && sections[t]) {
#else
            if (kind >= RGB8) {
#endif
                skipped(kind, sections[t], 1, 20, 0xFFFF);
                continue;
            }
            one(memory, kind, sections[t], 1, W, H, 20, 0xFFFF);
        }
    }

    /* RLE codes into 1-bit bitmaps from scans past 0: from the last one
       they set nothing (edge-*-w32-*.txt). */
    for (t = 1; t >= 0; --t) {
#ifndef _WIN32
        if (sections[t])
            continue;
#endif
        for (kind = RLE4; kind >= RLE8; --kind) {
#ifdef _WIN32
            one(memory, kind, sections[t], 1, W, H, 20, H);
            one(memory, kind, sections[t], 1, W, H, 1, H);
#else
            /* Win16 faults on these as on start H - 1
               (edge-pii350-virge-w16-8.txt). */
            skipped(kind, sections[t], 1, 20, H);
#endif
        }
    }
#ifndef _WIN32
    /* From scan 1, last: a fault ends the log here. */
    one(memory, RLE8, 0, 1, W, H, 1, H);
#endif

    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    say("done\r\n");
    _lclose(log_file);
    return 0;
}
