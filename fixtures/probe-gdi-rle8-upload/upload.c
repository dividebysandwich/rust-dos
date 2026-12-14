#include <windows.h>
#include <mmsystem.h>
#include <stdio.h>
#include <string.h>

#ifndef WIDTH
#define WIDTH 416
#endif
#ifndef HEIGHT
#define HEIGHT 158
#endif
#define RUNS 128
#define MAX_PACKETS 48

static struct {
    BITMAPINFOHEADER header;
    RGBQUAD colors[256];
} dib;
static BYTE pixels[HEIGHT * (2 * MAX_PACKETS + 2) + 2];

static void make_dib(unsigned packets)
{
    unsigned i, row, part;
    BYTE *out = pixels;
    dib.header.biSize = sizeof(dib.header);
    dib.header.biWidth = WIDTH;
    dib.header.biHeight = HEIGHT;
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
    for (row = 0; row < HEIGHT; ++row) {
        for (part = 0; part < packets; ++part) {
            *out++ = WIDTH / packets + (part < WIDTH % packets);
            *out++ = (BYTE)(row + part * 7);
        }
        *out++ = 0;
        *out++ = 0;
    }
    *out++ = 0;
    *out++ = 1;
    dib.header.biSizeImage = out - pixels;
}

int PASCAL WinMain(HINSTANCE instance, HINSTANCE previous, LPSTR cmd, int show)
{
    HDC screen, memory;
    HBITMAP image, old;
    unsigned i, packets, failures = 0;
    DWORD start, elapsed;
    COLORREF color, expected;
    HFILE log;
    char line[160];
    (void)instance;
    (void)previous;
    (void)cmd;
    (void)show;

    screen = GetDC(NULL);
    if (!screen)
        return 1;
    image = CreateCompatibleBitmap(screen, WIDTH, HEIGHT);
    if (!image)
        return 2;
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
    for (packets = 8; packets <= MAX_PACKETS; packets += 20) {
        make_dib(packets);
        start = timeGetTime();
        for (i = 0; i < RUNS; ++i) {
            pixels[1] = (BYTE)((i ^ (packets == 28)) & 1);
            if (SetDIBits(screen, image, 0, HEIGHT, pixels,
                          (BITMAPINFO FAR *)&dib, DIB_RGB_COLORS) != HEIGHT)
                ++failures;
        }
        elapsed = timeGetTime() - start;
        old = SelectObject(memory, image);
        color = GetPixel(memory, 0, HEIGHT - 1);
        SelectObject(memory, old);
        expected = packets == 28 ? RGB(0, 0, 0) : RGB(255, 255, 255);
        if (color != expected)
            ++failures;
        sprintf(line,
                "rle8 %ux%u runs_per_row=%u iterations=%u mm_ms=%lu failures=%u pixel=%08lx\r\n",
                WIDTH, HEIGHT, packets, RUNS, elapsed, failures, color);
        _lwrite(log, line, strlen(line));
    }
    timeEndPeriod(1);
    DeleteDC(memory);
    DeleteObject(image);
    _lwrite(log, "done\r\n", 6);
    _lclose(log);
    ReleaseDC(NULL, screen);
    return 0;
}
