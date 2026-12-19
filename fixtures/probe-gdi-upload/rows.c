/* Where SetDIBits puts each row of the DIB, by source format and scan
   range, and what it returns. Each row of the 64x40 DIB has colours of
   its own: the left half of row r (from the bottom of the bits as they
   lie in memory) RGB(4r+2, 0x11, 0x22), the right half RGB(0x33, 4r+2,
   0x44); RLE4 has 16 colours, so its left half says r mod 16 and its
   right half r / 16. Each case starts from a white bitmap, so white
   is a row SetDIBits left alone. For each case the log has the return
   and the colour of every row of the bitmap at x=1 and x=62, top first.
   Then into a monochrome bitmap and a 1-bit DIB section, each through a
   DC of its own (CreateDC "DISPLAY"), with the depth of the bitmaps
   CreateCompatibleBitmap makes for that DC after the call. Built for
   Win16 and Win32. Run on a desktop of more than 8 bits, where the
   colours come out as they are. */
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

static const char *log_name;

/* Win16 closes the log after each line, so that it keeps what came
   before a call that ends the program (DIBENG.DLL faults on some). */
static void say(const char *text)
{
    _lwrite(log_file, text, strlen(text));
#ifndef _WIN32
    _lclose(log_file);
    log_file = _lopen(log_name, OF_WRITE);
    _llseek(log_file, 0, 2);
#endif
}

enum { RLE8, RLE4, RGB8, RGB24, RGB8TD, RGB24TD, GREY24, RLE8EOL, RLE8DELTA, KINDS };
static const char *const kinds[KINDS] = {"rle8", "rle4", "rgb8", "rgb24", "rgb8td", "rgb24td",
                                         "grey24", "rle8eol", "rle8delta"};

static void set(RGBQUAD *q, int r, int g, int b)
{
    q->rgbRed = (BYTE)r;
    q->rgbGreen = (BYTE)g;
    q->rgbBlue = (BYTE)b;
    q->rgbReserved = 0;
}

/* The DIB of `kind`: `rows` rows of codes for RLE (fewer than H ends
   the bitmap early). */
static void make(int kind, unsigned rows)
{
    unsigned i, row, x;
    DWORD stride;
    HPB out = bits;
    memset(&dib, 0, sizeof(dib));
    dib.header.biSize = sizeof(dib.header);
    dib.header.biWidth = W;
    dib.header.biHeight = H;
    dib.header.biPlanes = 1;
    switch (kind) {
    case RLE8:
    case RLE8EOL:
    case RLE8DELTA:
        dib.header.biBitCount = 8;
        dib.header.biCompression = BI_RLE8;
        for (i = 0; i < 64; ++i) {
            set(&dib.colors[i], 4 * i + 2, 0x11, 0x22);
            set(&dib.colors[64 + i], 0x33, 4 * i + 2, 0x44);
        }
        for (row = 0; row < rows; ++row) {
            if (kind == RLE8DELTA) {
                /* The left half skipped by a delta. */
                *out++ = 0;
                *out++ = 2;
                *out++ = W / 2;
                *out++ = 0;
            } else {
                *out++ = W / 2;
                *out++ = (BYTE)row;
            }
            if (kind != RLE8EOL) {
                /* RLE8EOL ends the line after its left half. */
                *out++ = W / 2;
                *out++ = (BYTE)(64 + row);
            }
            *out++ = 0;
            *out++ = 0;
        }
        *out++ = 0;
        *out++ = 1;
        dib.header.biSizeImage = (DWORD)(out - bits);
        break;
    case RLE4:
        dib.header.biBitCount = 4;
        dib.header.biCompression = BI_RLE4;
        dib.header.biClrUsed = 16;
        for (i = 0; i < 16; ++i)
            set(&dib.colors[i], 16 * i + 2, 0x11, 0x22);
        for (row = 0; row < rows; ++row) {
            *out++ = W / 2;
            *out++ = (BYTE)((row & 15) * 17);
            *out++ = W / 2;
            *out++ = (BYTE)((row >> 4) * 17);
            *out++ = 0;
            *out++ = 0;
        }
        *out++ = 0;
        *out++ = 1;
        dib.header.biSizeImage = (DWORD)(out - bits);
        break;
    case RGB8:
    case RGB8TD:
        dib.header.biBitCount = 8;
        for (i = 0; i < 64; ++i) {
            set(&dib.colors[i], 4 * i + 2, 0x11, 0x22);
            set(&dib.colors[64 + i], 0x33, 4 * i + 2, 0x44);
        }
        for (row = 0; row < H; ++row)
            for (x = 0; x < W; ++x)
                *out++ = (BYTE)(x < W / 2 ? row : 64 + row);
        break;
    default: /* RGB24, RGB24TD, GREY24 */
        dib.header.biBitCount = 24;
        stride = ((DWORD)W * 24 + 31) / 32 * 4;
        for (row = 0; row < H; ++row) {
            HPB p = bits + stride * row;
            for (x = 0; x < W; ++x) {
                BYTE r, g, b;
                if (kind == GREY24) {
                    /* Left: grey 6r+8; right: a colour whose sum and
                       weighted brightness disagree. */
                    BYTE v = (BYTE)(6 * row + 8);
                    if (x < W / 2)
                        r = g = b = v;
                    else {
                        r = (BYTE)(row & 1 ? 255 : 6 * row);
                        g = (BYTE)(row & 1 ? 6 * row : 255 - 6 * row);
                        b = (BYTE)(row & 2 ? 255 : 0);
                    }
                } else if (x < W / 2) {
                    r = (BYTE)(4 * row + 2), g = 0x11, b = 0x22;
                } else {
                    r = 0x33, g = (BYTE)(4 * row + 2), b = 0x44;
                }
                p[3 * x] = b;
                p[3 * x + 1] = g;
                p[3 * x + 2] = r;
            }
        }
        break;
    }
    if (kind == RGB8TD || kind == RGB24TD)
        dib.header.biHeight = -H;
}

/* Every row of `image` at x=1 and x=62, top first. */
static void rows(HDC memory, HBITMAP image, int bh)
{
    char line[640];
    HBITMAP old = SelectObject(memory, image);
    int y, side, n;
    for (side = 0; side < 2; ++side) {
        n = sprintf(line, "  %s:", side ? "right" : "left");
        for (y = 0; y < bh; ++y)
            n += sprintf(line + n, " %06lx", GetPixel(memory, side ? W - 2 : 1, y) & 0xFFFFFFL);
        strcpy(line + n, "\r\n");
        say(line);
    }
    SelectObject(memory, old);
}

static void one(HDC screen, HDC memory, int kind, unsigned rows_coded, int bw, int bh,
                UINT start, UINT lines)
{
    HBITMAP image, old;
    int result;
    char line[160];
    image = CreateCompatibleBitmap(screen, bw, bh);
    old = SelectObject(memory, image);
    PatBlt(memory, 0, 0, bw, bh, WHITENESS);
    SelectObject(memory, old);
    make(kind, rows_coded);
    result = SetDIBits(screen, image, start, lines, (void HUGEP *)bits,
                       (BITMAPINFO FAR *)&dib, DIB_RGB_COLORS);
    sprintf(line, "%s coded=%u bitmap=%dx%d start=%u lines=%u returned=%d\r\n", kinds[kind],
            rows_coded, bw, bh, start, lines, result);
    say(line);
    rows(memory, image, bh);
    DeleteObject(image);
}

/* Into a monochrome bitmap or (Win32) a 1-bit DIB section, through a
   DC of its own. */
static void into_one_bit(HDC memory, int kind, int section)
{
    HBITMAP image, old, probe;
    HDC dc = CreateDC("DISPLAY", NULL, NULL, NULL);
    BITMAP info;
    int result, compat;
    char line[200];
    image = 0;
    if (section) {
#ifdef _WIN32
        static struct {
            BITMAPINFOHEADER header;
            RGBQUAD colors[2];
        } one;
        void *pixels;
        memset(&one, 0, sizeof(one));
        one.header.biSize = sizeof(one.header);
        one.header.biWidth = W;
        one.header.biHeight = H;
        one.header.biPlanes = 1;
        one.header.biBitCount = 1;
        set(&one.colors[1], 255, 255, 255);
        image = CreateDIBSection(dc, (BITMAPINFO *)&one, DIB_RGB_COLORS, &pixels, NULL, 0);
#endif
    } else {
        image = CreateBitmap(W, H, 1, 1, NULL);
    }
    if (!image) {
        DeleteDC(dc);
        return;
    }
    old = SelectObject(memory, image);
    PatBlt(memory, 0, 0, W, H, WHITENESS);
    SelectObject(memory, old);
    make(kind, H);
    result = SetDIBits(dc, image, 0, H, (void HUGEP *)bits, (BITMAPINFO FAR *)&dib,
                       DIB_RGB_COLORS);
    probe = CreateCompatibleBitmap(dc, 8, 8);
    GetObject(probe, sizeof(info), &info);
    compat = info.bmBitsPixel * info.bmPlanes;
    DeleteObject(probe);
    sprintf(line, "%s into %s returned=%d dc_compat_bits=%d\r\n", kinds[kind],
            section ? "section1" : "mono", result, compat);
    say(line);
    rows(memory, image, H);
    DeleteDC(dc);
    DeleteObject(image);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    static const UINT range[][2] = {
        {0, H}, {0, H - 1}, {0, H / 2}, {0, 1}, {0, H + 1}, {0, 0x7FFF}, {0, 0x8000},
        {0, 0x9000}, {0, 0xFFFE}, {0, 0xFFFF}, {1, H}, {1, H - 1}, {H / 2, H / 2},
        {H / 2, H}, {H - 1, H}, {H - 1, 1}, {H, H}, {1, 0xFFFF}, {H / 2, 0xFFFF}};
    static const int kinds_run[6] = {RLE8, RLE4, RGB8, RGB24, RGB8TD, RGB24TD};
    HDC screen, memory;
    HGLOBAL mem;
    unsigned i, k;
    char line[80];
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    log_name = "C:\\ROWS.LOG";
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
    for (k = 0; k < 6; ++k) {
        int kind = kinds_run[k];
        for (i = 0; i < sizeof(range) / sizeof(range[0]); ++i)
            one(screen, memory, kind, H, W, H, range[i][0], range[i][1]);
        one(screen, memory, kind, H, W, H + 8, 0, H);
        one(screen, memory, kind, H, W, H + 8, 0, H / 2);
        one(screen, memory, kind, H, W, H + 8, H / 2, H / 2);
    }
#ifdef MORE
    /* Line counts past 16 bits, and RLE rows that leave pixels out. */
    one(screen, memory, RGB8, H, W, H, 0, 0x10000UL + H);
    one(screen, memory, RLE8, H, W, H, 0, 0x10000UL + H);
    one(screen, memory, RGB8, H, W, H, 0, 0x10000UL);
    one(screen, memory, RLE8EOL, H, W, H, 0, H);
    one(screen, memory, RLE8DELTA, H, W, H, 0, H);
#endif
    /* RLE codes that end the bitmap after 20 rows. */
    one(screen, memory, RLE8, H / 2, W, H, 0, H);
    one(screen, memory, RLE8, H / 2, W, H, H / 2, H / 2);
    for (k = 0; k < 5; ++k) {
        static const int one_bit[5] = {RLE8, RLE4, RGB8, RGB24, GREY24};
        into_one_bit(memory, one_bit[k], 0);
        into_one_bit(memory, one_bit[k], 1);
    }
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    say("done\r\n");
    _lclose(log_file);
    return 0;
}
