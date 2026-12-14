#include <windows.h>
#include <mmsystem.h>
#include <stdio.h>
#include <string.h>

#define RUNS 128
#define MAX_PACKETS 48

static struct {
    BITMAPINFOHEADER header;
    RGBQUAD colors[256];
} dib;
static BYTE pixels[158 * (2 * MAX_PACKETS + 2) + 2];

static void make_dib(unsigned width, unsigned height, unsigned packets)
{
    unsigned i, row, part;
    BYTE *out = pixels;
    dib.header.biSize = sizeof(dib.header);
    dib.header.biWidth = width;
    dib.header.biHeight = height;
    dib.header.biPlanes = 1;
    dib.header.biBitCount = 8;
    dib.header.biCompression = BI_RLE8;
    for (i = 0; i < 256; ++i) {
        dib.colors[i].rgbRed = i;
        dib.colors[i].rgbGreen = i ^ 0x31;
        dib.colors[i].rgbBlue = 255 - i;
    }
    memset(&dib.colors[0], 0, sizeof(RGBQUAD));
    dib.colors[1].rgbRed = 255;
    dib.colors[1].rgbGreen = 255;
    dib.colors[1].rgbBlue = 255;
    for (row = 0; packets && row < height; ++row) {
        for (part = 0; part < packets; ++part) {
            *out++ = width / packets + (part < width % packets);
            *out++ = (BYTE)(row + part * 7);
        }
        *out++ = 0;
        *out++ = 0;
    }
    *out++ = 0;
    *out++ = 1;
    dib.header.biSizeImage = out - pixels;
}

static void batch(HDC screen, HDC memory, HFILE log, unsigned width,
                  unsigned height, unsigned packets, unsigned lines)
{
    HBITMAP image, old;
    unsigned i, failures = 0;
    int result = 0;
    DWORD start, elapsed;
    COLORREF color, expected;
    char line[160];

    image = CreateCompatibleBitmap(screen, width, height);
    if (!image)
        return;
#ifdef SPARSE
    old = SelectObject(memory, image);
    PatBlt(memory, 0, 0, width, height, WHITENESS);
    sprintf(line, "before top=%08lx bottom=%08lx\r\n",
            GetPixel(memory, 0, 0), GetPixel(memory, 0, height - 1));
    _lwrite(log, line, strlen(line));
    SelectObject(memory, old);
    make_dib(width, height / 2, packets);
    dib.header.biHeight = height;
#else
    make_dib(width, height, packets);
#endif
    start = timeGetTime();
    for (i = 0; i < RUNS; ++i) {
        if (packets)
            pixels[1] = (BYTE)((i ^ (packets == 28)) & 1);
        result = SetDIBits(screen, image, 0, lines, pixels,
                           (BITMAPINFO FAR *)&dib, DIB_RGB_COLORS);
        if (result != (int)height)
            ++failures;
    }
    elapsed = timeGetTime() - start;
    old = SelectObject(memory, image);
    color = GetPixel(memory, 0, height - 1);
#ifdef SPARSE
    sprintf(line, "after top=%08lx bottom=%08lx\r\n",
            GetPixel(memory, 0, 0), color);
    _lwrite(log, line, strlen(line));
#endif
    SelectObject(memory, old);
    expected = packets == 28 ? RGB(0, 0, 0) : RGB(255, 255, 255);
    if (packets && color != expected)
        ++failures;
    sprintf(line,
            "rle8 %ux%u runs=%u lines=%u returned=%d iterations=%u "
            "mm_ms=%lu errors=%u pixel=%08lx\r\n",
            width, height, packets, lines, result, RUNS, elapsed, failures, color);
    _lwrite(log, line, strlen(line));
    DeleteObject(image);
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HDC screen, memory;
#ifndef SPARSE
    unsigned packets;
#endif
    HFILE log;
    char line[160];
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;

    screen = GetDC(NULL);
    if (!screen)
        return 1;
    log = _lcreat("C:\\BLIT.LOG", 0);
    if (log == HFILE_ERROR)
        return 4;
    sprintf(line, "desktop=%ux%u bpp=%u\r\n",
            GetDeviceCaps(screen, HORZRES), GetDeviceCaps(screen, VERTRES),
            GetDeviceCaps(screen, PLANES) * GetDeviceCaps(screen, BITSPIXEL));
    _lwrite(log, line, strlen(line));
    memory = CreateCompatibleDC(screen);
    if (!memory)
        return 3;
    timeBeginPeriod(1);
#ifdef SPARSE
    batch(screen, memory, log, 416, 158, 0, 158);
    batch(screen, memory, log, 416, 158, 28, 158);
#else
    for (packets = 8; packets <= MAX_PACKETS; packets += 20) {
        batch(screen, memory, log, 416, 158, packets, 158);
        batch(screen, memory, log, 192, 96, packets, 96);
    }
    batch(screen, memory, log, 416, 158, 28, 159);
    batch(screen, memory, log, 416, 158, 28, 158);
    batch(screen, memory, log, 416, 158, 0, 158);
    batch(screen, memory, log, 1, 1, 1, 1);
    batch(screen, memory, log, 32, 32, 8, 32);
#endif
    timeEndPeriod(1);
    DeleteDC(memory);
    _lwrite(log, "done\r\n", 6);
    _lclose(log);
    ReleaseDC(NULL, screen);
    return 0;
}
