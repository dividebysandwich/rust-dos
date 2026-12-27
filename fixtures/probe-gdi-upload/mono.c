/* Which colours SetDIBits makes white in a monochrome bitmap. A DIB of
   8x256 has one colour a row: the 20 static colours of the system
   palette, then 236 others spread over the RGB cube. It goes into a
   monochrome bitmap from 24-bit bits, from 8-bit bits with that colour
   table, and from RLE8 codes with it, and the log has each row's colour
   and whether it came out white. Built for Win16 and Win32; with MORE
   (MONOM16.EXE, MONOM32.EXE), also RLE4 codes, 5:6:5 bits and 1-bit
   bits of tables other than black and white. */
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

#ifndef BI_BITFIELDS
#define BI_BITFIELDS 3L
#endif

#define W 8
#define H 256

static struct {
    BITMAPINFOHEADER header;
    RGBQUAD colors[256];
} dib;
static HPB bits;
static HFILE log_file;
static const char *log_name = "C:\\MONO.LOG";
static BYTE rgb[H][3];

static void say(const char *text)
{
    _lwrite(log_file, text, strlen(text));
#ifndef _WIN32
    _lclose(log_file);
    log_file = _lopen(log_name, OF_WRITE);
    _llseek(log_file, 0, 2);
#endif
}

static void colours(void)
{
    static const BYTE statics[20][3] = {
        {0, 0, 0}, {128, 0, 0}, {0, 128, 0}, {128, 128, 0}, {0, 0, 128},
        {128, 0, 128}, {0, 128, 128}, {192, 192, 192}, {192, 220, 192}, {166, 202, 240},
        {255, 251, 240}, {160, 160, 164}, {128, 128, 128}, {255, 0, 0}, {0, 255, 0},
        {255, 255, 0}, {0, 0, 255}, {255, 0, 255}, {0, 255, 255}, {255, 255, 255}};
    unsigned i;
    DWORD seed = 12345;
    for (i = 0; i < 20; ++i)
        memcpy(rgb[i], statics[i], 3);
    for (i = 20; i < H; ++i) {
        if (i < 20 + 64) {
            /* A grey ramp near the middle, and the pure primaries' ramps. */
            unsigned k = i - 20;
            BYTE v = (BYTE)(96 + k);
            if (k < 32)
                rgb[i][0] = rgb[i][1] = rgb[i][2] = v;
            else {
                rgb[i][0] = 0;
                rgb[i][1] = (BYTE)(160 + 3 * (k - 32));
                rgb[i][2] = 0;
            }
            continue;
        }
        seed = seed * 1103515245UL + 12345UL;
        rgb[i][0] = (BYTE)(seed >> 16);
        seed = seed * 1103515245UL + 12345UL;
        rgb[i][1] = (BYTE)(seed >> 16);
        seed = seed * 1103515245UL + 12345UL;
        rgb[i][2] = (BYTE)(seed >> 16);
    }
}

static void make(int kind)
{
    unsigned i, row, x;
    HPB out = bits;
    memset(&dib, 0, sizeof(dib));
    dib.header.biSize = sizeof(dib.header);
    dib.header.biWidth = W;
    dib.header.biHeight = H;
    dib.header.biPlanes = 1;
    for (i = 0; i < 256; ++i) {
        dib.colors[i].rgbRed = rgb[i][0];
        dib.colors[i].rgbGreen = rgb[i][1];
        dib.colors[i].rgbBlue = rgb[i][2];
    }
    if (kind == 0) {
        dib.header.biBitCount = 24;
        for (row = 0; row < H; ++row)
            for (x = 0; x < W; ++x) {
                *out++ = rgb[row][2];
                *out++ = rgb[row][1];
                *out++ = rgb[row][0];
            }
    } else if (kind == 1) {
        dib.header.biBitCount = 8;
        for (row = 0; row < H; ++row)
            for (x = 0; x < W; ++x)
                *out++ = (BYTE)row;
    } else if (kind == 3) {
        dib.header.biBitCount = 16;
        for (row = 0; row < H; ++row)
            for (x = 0; x < W; ++x) {
                WORD v = (WORD)((rgb[row][0] >> 3) << 10 | (rgb[row][1] >> 3) << 5 |
                                rgb[row][2] >> 3);
                *out++ = (BYTE)v;
                *out++ = (BYTE)(v >> 8);
            }
    } else if (kind == 4) {
        dib.header.biBitCount = 32;
        for (row = 0; row < H; ++row)
            for (x = 0; x < W; ++x) {
                *out++ = rgb[row][2];
                *out++ = rgb[row][1];
                *out++ = rgb[row][0];
                *out++ = 0;
            }
    } else {
        dib.header.biBitCount = 8;
        dib.header.biCompression = BI_RLE8;
        for (row = 0; row < H; ++row) {
            *out++ = W;
            *out++ = (BYTE)row;
            *out++ = 0;
            *out++ = 0;
        }
        *out++ = 0;
        *out++ = 1;
        dib.header.biSizeImage = (DWORD)(out - bits);
    }
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    static const char *const kinds[5] = {"rgb24", "rgb8", "rle8", "rgb16", "rgb32"};
    HDC screen, memory;
    HGLOBAL mem;
    HBITMAP image, old;
    int kind, result;
    unsigned row, x;
    char line[120];
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;
    log_file = _lcreat(log_name, 0);
    if (log_file == HFILE_ERROR)
        return 4;
    mem = GlobalAlloc(ALLOC_FLAGS, 9000);
    bits = mem ? (HPB)GlobalLock(mem) : 0;
    if (!bits)
        return 5;
    colours();
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(screen);
    sprintf(line, "desktop bits=%d\r\n", GetDeviceCaps(screen, BITSPIXEL));
    say(line);
    for (kind = 0; kind < 5; ++kind) {
        image = CreateBitmap(W, H, 1, 1, NULL);
        old = SelectObject(memory, image);
        PatBlt(memory, 0, 0, W, H, BLACKNESS);
        SelectObject(memory, old);
        make(kind);
        result = SetDIBits(screen, image, 0, H, (void HUGEP *)bits, (BITMAPINFO FAR *)&dib,
                           DIB_RGB_COLORS);
        sprintf(line, "%s returned=%d\r\n", kinds[kind], result);
        say(line);
        old = SelectObject(memory, image);
        for (row = 0; row < H; ++row) {
            /* Row `row` of the DIB, from its bottom, is the bitmap's row
               H - 1 - row. */
            COLORREF c = GetPixel(memory, 3, H - 1 - row);
            sprintf(line, "  %u %02x%02x%02x %s\r\n", row, rgb[row][0], rgb[row][1], rgb[row][2],
                    c == RGB(255, 255, 255) ? "white" : c == 0 ? "black" : "other");
            say(line);
        }
        SelectObject(memory, old);
        DeleteObject(image);
    }
    /* 4-bit bits, 16 colours at a time, into a bitmap of 16 rows. */
    say("rgb4 returned=16\r\n");
    for (kind = 0; kind < H / 16; ++kind) {
        HPB out = bits;
        image = CreateBitmap(W, 16, 1, 1, NULL);
        memset(&dib, 0, sizeof(dib));
        dib.header.biSize = sizeof(dib.header);
        dib.header.biWidth = W;
        dib.header.biHeight = 16;
        dib.header.biPlanes = 1;
        dib.header.biBitCount = 4;
        dib.header.biClrUsed = 16;
        for (row = 0; row < 16; ++row) {
            dib.colors[row].rgbRed = rgb[16 * kind + row][0];
            dib.colors[row].rgbGreen = rgb[16 * kind + row][1];
            dib.colors[row].rgbBlue = rgb[16 * kind + row][2];
            for (x = 0; x < W / 2; ++x)
                *out++ = (BYTE)(row * 17);
        }
        result = SetDIBits(screen, image, 0, 16, (void HUGEP *)bits, (BITMAPINFO FAR *)&dib,
                           DIB_RGB_COLORS);
        old = SelectObject(memory, image);
        for (row = 0; row < 16; ++row) {
            unsigned r = 16 * kind + row;
            COLORREF c = GetPixel(memory, 3, 15 - row);
            sprintf(line, "  %u %02x%02x%02x %s\r\n", r, rgb[r][0], rgb[r][1], rgb[r][2],
                    result != 16 ? "failed"
                    : c == RGB(255, 255, 255) ? "white" : c == 0 ? "black" : "other");
            say(line);
        }
        SelectObject(memory, old);
        DeleteObject(image);
    }
#ifdef MORE
    /* RLE4 codes, 16 colours at a time, into a bitmap of 16 rows: RLE
       codes into a monochrome bitmap return 1. */
    say("rle4 returned=1\r\n");
    for (kind = 0; kind < H / 16; ++kind) {
        HPB out = bits;
        image = CreateBitmap(W, 16, 1, 1, NULL);
        memset(&dib, 0, sizeof(dib));
        dib.header.biSize = sizeof(dib.header);
        dib.header.biWidth = W;
        dib.header.biHeight = 16;
        dib.header.biPlanes = 1;
        dib.header.biBitCount = 4;
        dib.header.biCompression = BI_RLE4;
        dib.header.biClrUsed = 16;
        for (row = 0; row < 16; ++row) {
            dib.colors[row].rgbRed = rgb[16 * kind + row][0];
            dib.colors[row].rgbGreen = rgb[16 * kind + row][1];
            dib.colors[row].rgbBlue = rgb[16 * kind + row][2];
            *out++ = W;
            *out++ = (BYTE)(row * 17);
            *out++ = 0;
            *out++ = 0;
        }
        *out++ = 0;
        *out++ = 1;
        dib.header.biSizeImage = (DWORD)(out - bits);
        result = SetDIBits(screen, image, 0, 16, (void HUGEP *)bits, (BITMAPINFO FAR *)&dib,
                           DIB_RGB_COLORS);
        old = SelectObject(memory, image);
        for (row = 0; row < 16; ++row) {
            unsigned r = 16 * kind + row;
            COLORREF c = GetPixel(memory, 3, 15 - row);
            sprintf(line, "  %u %02x%02x%02x %s\r\n", r, rgb[r][0], rgb[r][1], rgb[r][2],
                    result != 1 ? "failed"
                    : c == RGB(255, 255, 255) ? "white" : c == 0 ? "black" : "other");
            say(line);
        }
        SelectObject(memory, old);
        DeleteObject(image);
    }
    /* 16-bit bits of 5:6:5 masks (BI_BITFIELDS). */
    {
        struct {
            BITMAPINFOHEADER header;
            DWORD masks[3];
        } f;
        HPB out = bits;
        memset(&f, 0, sizeof(f));
        f.header.biSize = sizeof(f.header);
        f.header.biWidth = W;
        f.header.biHeight = H;
        f.header.biPlanes = 1;
        f.header.biBitCount = 16;
        f.header.biCompression = BI_BITFIELDS;
        f.masks[0] = 0xF800;
        f.masks[1] = 0x07E0;
        f.masks[2] = 0x001F;
        for (row = 0; row < H; ++row)
            for (x = 0; x < W; ++x) {
                WORD v = (WORD)((rgb[row][0] >> 3) << 11 | (rgb[row][1] >> 2) << 5 |
                                rgb[row][2] >> 3);
                *out++ = (BYTE)v;
                *out++ = (BYTE)(v >> 8);
            }
        image = CreateBitmap(W, H, 1, 1, NULL);
        result = SetDIBits(screen, image, 0, H, (void HUGEP *)bits, (BITMAPINFO FAR *)&f,
                           DIB_RGB_COLORS);
        sprintf(line, "rgb565 returned=%d\r\n", result);
        say(line);
        old = SelectObject(memory, image);
        for (row = 0; row < H; ++row) {
            COLORREF c = GetPixel(memory, 3, H - 1 - row);
            sprintf(line, "  %u %02x%02x%02x %s\r\n", row, rgb[row][0], rgb[row][1],
                    rgb[row][2],
                    c == RGB(255, 255, 255) ? "white" : c == 0 ? "black" : "other");
            say(line);
        }
        /* An even pixel goes by another rule than the odd one above. */
        say("rgb565 pixel 2\r\n");
        for (row = 0; row < H; ++row) {
            COLORREF c = GetPixel(memory, 2, H - 1 - row);
            sprintf(line, "  %u %02x%02x%02x %s\r\n", row, rgb[row][0], rgb[row][1],
                    rgb[row][2],
                    c == RGB(255, 255, 255) ? "white" : c == 0 ? "black" : "other");
            say(line);
        }
        SelectObject(memory, old);
        DeleteObject(image);
    }
    /* 1-bit bits of two colours a call, row 0 of colour 0 and row 1 of
       colour 1: each colour as the first and as the second of a table
       with the next one. */
    say("rgb1 returned=2\r\n");
    for (kind = 0; kind < H; ++kind) {
        unsigned other = (kind + 1) % H, k;
        image = CreateBitmap(W, 2, 1, 1, NULL);
        memset(&dib, 0, sizeof(dib));
        dib.header.biSize = sizeof(dib.header);
        dib.header.biWidth = W;
        dib.header.biHeight = 2;
        dib.header.biPlanes = 1;
        dib.header.biBitCount = 1;
        dib.header.biClrUsed = 2;
        for (k = 0; k < 2; ++k) {
            unsigned c = k ? other : (unsigned)kind;
            dib.colors[k].rgbRed = rgb[c][0];
            dib.colors[k].rgbGreen = rgb[c][1];
            dib.colors[k].rgbBlue = rgb[c][2];
        }
        for (k = 0; k < 8; ++k)
            bits[k] = (BYTE)(k < 4 ? 0 : 0xFF);
        result = SetDIBits(screen, image, 0, 2, (void HUGEP *)bits, (BITMAPINFO FAR *)&dib,
                           DIB_RGB_COLORS);
        old = SelectObject(memory, image);
        for (k = 0; k < 2; ++k) {
            unsigned c = k ? other : (unsigned)kind;
            COLORREF p = GetPixel(memory, 3, 1 - k);
            sprintf(line, "  %u %02x%02x%02x %s %s\r\n", c, rgb[c][0], rgb[c][1], rgb[c][2],
                    result != 2 ? "failed"
                    : p == RGB(255, 255, 255) ? "white" : p == 0 ? "black" : "other",
                    k ? "second" : "first");
            say(line);
        }
        SelectObject(memory, old);
        DeleteObject(image);
    }
#endif
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    say("done\r\n");
    _lclose(log_file);
    return 0;
}
