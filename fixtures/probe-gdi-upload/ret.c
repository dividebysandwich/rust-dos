/* What SetDIBits returns for scan ranges and bitmap sizes that don't
   match the DIB, by source format: RLE8, RLE4, uncompressed 8 and 24
   bits bottom up, and 8 bits top down. One call each into a fresh
   bitmap compatible with the screen. Built for Win16 and Win32. */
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

static void make(int kind)
{
    unsigned i, row;
    DWORD stride, size;
    HPB out = bits;
    memset(&dib.header, 0, sizeof(dib.header));
    dib.header.biSize = sizeof(dib.header);
    dib.header.biWidth = W;
    dib.header.biHeight = H;
    dib.header.biPlanes = 1;
    for (i = 0; i < 256; ++i) {
        dib.colors[i].rgbRed = (BYTE)i;
        dib.colors[i].rgbGreen = (BYTE)(255 - i);
        dib.colors[i].rgbBlue = (BYTE)(i * 3);
        dib.colors[i].rgbReserved = 0;
    }
    switch (kind) {
    case 0: /* RLE8: two runs a row */
        dib.header.biBitCount = 8;
        dib.header.biCompression = BI_RLE8;
        for (row = 0; row < H; ++row) {
            *out++ = W / 2;
            *out++ = (BYTE)row;
            *out++ = W / 2;
            *out++ = (BYTE)(row + 100);
            *out++ = 0;
            *out++ = 0;
        }
        *out++ = 0;
        *out++ = 1;
        dib.header.biSizeImage = (DWORD)(out - bits);
        break;
    case 1: /* RLE4 */
        dib.header.biBitCount = 4;
        dib.header.biCompression = BI_RLE4;
        dib.header.biClrUsed = 16;
        for (row = 0; row < H; ++row) {
            *out++ = W / 2;
            *out++ = (BYTE)((row & 15) * 17);
            *out++ = W / 2;
            *out++ = 0x5a;
            *out++ = 0;
            *out++ = 0;
        }
        *out++ = 0;
        *out++ = 1;
        dib.header.biSizeImage = (DWORD)(out - bits);
        break;
    default: /* 2: RGB8, 3: RGB24, 4: RGB8 top down */
        dib.header.biBitCount = kind == 3 ? 24 : 8;
        dib.header.biCompression = BI_RGB;
        if (kind == 4)
            dib.header.biHeight = -H;
        stride = ((DWORD)W * dib.header.biBitCount + 31) / 32 * 4;
        size = stride * H;
        for (i = 0; i < (unsigned)size; ++i)
            bits[i] = (BYTE)(i * 7);
        dib.header.biSizeImage = size;
        break;
    }
}

static const char *const kinds[5] = {"rle8", "rle4", "rgb8", "rgb24", "rgb8td"};

/* Each row's pixel at column `x` of `image`, top first, six hex digits
   a row, after `name`. */
static void rows(HDC memory, HBITMAP image, int x, int bh, const char *name)
{
    char line[600];
    HBITMAP old = SelectObject(memory, image);
    int y, n = sprintf(line, "  %s x=%d:", name, x);
    for (y = 0; y < bh && n < 560; ++y)
        n += sprintf(line + n, " %06lx", GetPixel(memory, x, y) & 0xFFFFFFL);
    SelectObject(memory, old);
    strcpy(line + n, "\r\n");
    say(line);
}

/* Every row after a call with `lines` of 0x8000 and more, or a start
   past 0: what Windows drew though it returned 0. */
static void many_rows(HDC screen, HDC memory, int kind, UINT start, UINT lines)
{
    HBITMAP image, old;
    int result;
    char line[160];
    image = CreateCompatibleBitmap(screen, W, H);
    old = SelectObject(memory, image);
    PatBlt(memory, 0, 0, W, H, WHITENESS);
    SelectObject(memory, old);
    make(kind);
    result = SetDIBits(screen, image, start, lines, (void HUGEP *)bits,
                       (BITMAPINFO FAR *)&dib, DIB_RGB_COLORS);
    sprintf(line, "%s rows start=%u lines=%u returned=%d\r\n", kinds[kind], start, lines, result);
    say(line);
    rows(memory, image, 1, H, "left");
    rows(memory, image, W - 2, H, "right");
    DeleteObject(image);
}

/* Into a monochrome bitmap or (Win32) a 1-bit DIB section, through a DC
   of its own from GetDC(NULL): the return, the rows, and the DC after:
   the depth of the bitmaps CreateCompatibleBitmap makes for it, and
   for Win32 whether it holds the target. */
static void into_one_bit(HDC memory, int kind, int section)
{
    HBITMAP image, old, probe;
    HDC dc = GetDC(NULL), again;
    BITMAP info;
    int result, compat, compat_again;
    char line[200];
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
        one.colors[1].rgbRed = one.colors[1].rgbGreen = one.colors[1].rgbBlue = 255;
        image = CreateDIBSection(dc, (BITMAPINFO *)&one, DIB_RGB_COLORS, &pixels, NULL, 0);
#else
        ReleaseDC(NULL, dc);
        return;
#endif
    } else {
        image = CreateBitmap(W, H, 1, 1, NULL);
    }
    old = SelectObject(memory, image);
    PatBlt(memory, 0, 0, W, H, WHITENESS);
    SelectObject(memory, old);
    make(kind);
    result = SetDIBits(dc, image, 0, H, (void HUGEP *)bits, (BITMAPINFO FAR *)&dib,
                       DIB_RGB_COLORS);
    probe = CreateCompatibleBitmap(dc, 8, 8);
    GetObject(probe, sizeof(info), &info);
    compat = info.bmBitsPixel * info.bmPlanes;
    DeleteObject(probe);
#ifdef _WIN32
    sprintf(line, "%s into %s returned=%d dc_compat_bits=%d dc_holds_target=%d dc_bits=%d\r\n",
            kinds[kind], section ? "section1" : "mono", result, compat,
            GetCurrentObject(dc, OBJ_BITMAP) == image, GetDeviceCaps(dc, BITSPIXEL));
#else
    sprintf(line, "%s into %s returned=%d dc_compat_bits=%d dc_bits=%d\r\n", kinds[kind],
            section ? "section1" : "mono", result, compat, GetDeviceCaps(dc, BITSPIXEL));
#endif
    say(line);
    rows(memory, image, 1, H, "left");
    rows(memory, image, W - 2, H, "right");
    ReleaseDC(NULL, dc);
    again = GetDC(NULL);
    probe = CreateCompatibleBitmap(again, 8, 8);
    GetObject(probe, sizeof(info), &info);
    compat_again = info.bmBitsPixel * info.bmPlanes;
    DeleteObject(probe);
    sprintf(line, "  after ReleaseDC, GetDC(NULL) %s: dc_compat_bits=%d\r\n",
            again == dc ? "gave the same DC" : "gave another DC", compat_again);
    say(line);
    ReleaseDC(NULL, again);
    DeleteObject(image);
}

static void one(HDC screen, HDC memory, int kind, int bw, int bh, UINT start, UINT lines)
{
    HBITMAP image, old;
    int result;
    char line[160];
    COLORREF top, bottom;
    image = CreateCompatibleBitmap(screen, bw, bh);
    old = SelectObject(memory, image);
    PatBlt(memory, 0, 0, bw, bh, WHITENESS);
    SelectObject(memory, old);
    make(kind);
    result = SetDIBits(screen, image, start, lines, (void HUGEP *)bits,
                       (BITMAPINFO FAR *)&dib, DIB_RGB_COLORS);
    old = SelectObject(memory, image);
    top = GetPixel(memory, 1, 0);
    bottom = GetPixel(memory, 1, bh - 1);
    SelectObject(memory, old);
    sprintf(line, "%s bitmap=%dx%d start=%u lines=%u returned=%d top=%06lx bottom=%06lx\r\n",
            kinds[kind], bw, bh, start, lines, result, top & 0xFFFFFFL, bottom & 0xFFFFFFL);
    say(line);
    DeleteObject(image);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    static const UINT many[8] = {H - 1, H, H + 1, 2 * H, 1000, 0x7FFF, 0x8000, 0xFFFF};
    static const UINT starts[5] = {1, H - 1, H, H + 1, 2 * H};
    static const int sizes[6][2] = {{W - 8, H}, {W + 8, H}, {W, H - 8}, {W, H + 8},
                                    {W / 2, H / 2}, {2 * W, 2 * H}};
    HDC screen, memory;
    HGLOBAL mem;
    int kind;
    unsigned i;
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    log_name = "C:\\RET.LOG";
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
    for (kind = 0; kind < 5; ++kind) {
        for (i = 0; i < 8; ++i)
            one(screen, memory, kind, W, H, 0, many[i]);
        for (i = 0; i < 5; ++i)
            one(screen, memory, kind, W, H, starts[i], H);
        for (i = 0; i < 6; ++i)
            one(screen, memory, kind, sizes[i][0], sizes[i][1], 0, H);
    }
    {
        static const UINT big[7] = {0x7FFF, 0x8000, 0x9000, 0xC000, 0xFFF0, 0xFFFE, 0xFFFF};
        for (kind = 0; kind < 3; ++kind) {
            for (i = 0; i < 7; ++i)
                many_rows(screen, memory, kind, 0, big[i]);
            many_rows(screen, memory, kind, 1, 0xFFFF);
            many_rows(screen, memory, kind, 20, 0xFFFF);
        }
        for (kind = 0; kind < 3; ++kind) {
            into_one_bit(memory, kind, 0);
            into_one_bit(memory, kind, 1);
        }
    }
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    say("done\r\n");
    _lclose(log_file);
    return 0;
}
