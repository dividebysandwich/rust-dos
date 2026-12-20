/* FULL.EXE: what GetDIBits gives at 8, 4 and 1 bits a pixel for every
   value a bitmap of a 16-bit display can hold. The bitmap is a
   CreateCompatibleBitmap of the screen, 256 by 256, whose pixel (x, y)
   SetBitmapBits sets to the value y * 256 + x. GetBitmapBits reads it
   back, then GetDIBits reads it at 8, 4 and 1 bits, top-down, with the
   screen DC's default palette. Writes C:\FULL.LOG (the device's caps,
   the counts and tables, how many values GetBitmapBits gave back as
   set) and the indices as C:\F8.BIN, C:\F4.BIN and C:\F1.BIN, rows of
   256, 128 and 32 bytes; the log ends with "done". */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>

static struct {
    BITMAPINFOHEADER h;
    RGBQUAD c[256];
} info;

static void save(const char *name, const void *data, size_t n)
{
    FILE *f = fopen(name, "wb");
    if (f) {
        fwrite(data, 1, n, f);
        fclose(f);
    }
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    FILE *out = fopen("C:\\FULL.LOG", "w");
    HDC screen, mem;
    HBITMAP bmp;
    WORD *bits = malloc(65536 * 2);
    WORD *back = malloc(65536 * 2);
    BYTE *dib = malloc(65536);
    int depths[3] = {8, 4, 1};
    const char *names[3] = {"C:\\F8.BIN", "C:\\F4.BIN", "C:\\F1.BIN"};
    long i, same = 0;
    int d;
    (void)inst;
    (void)prev;
    (void)cmd;
    (void)show;
    if (!out || !bits || !back || !dib)
        return 1;
    screen = GetDC(NULL);
    fprintf(out, "bits=%d planes=%d\n", GetDeviceCaps(screen, BITSPIXEL),
            GetDeviceCaps(screen, PLANES));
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
    mem = CreateCompatibleDC(screen);
    for (d = 0; d < 3; d++) {
        int n = 1 << depths[d], k, got;
        memset(&info, 0, sizeof(info));
        info.h.biSize = sizeof(BITMAPINFOHEADER);
        info.h.biWidth = 256;
        info.h.biHeight = -256;
        info.h.biPlanes = 1;
        info.h.biBitCount = (WORD)depths[d];
        info.h.biCompression = BI_RGB;
        memset(dib, 0, 65536);
        got = GetDIBits(mem, bmp, 0, 256, dib, (BITMAPINFO *)&info, DIB_RGB_COLORS);
        fprintf(out, "get%d=%d clrused=%lu sizeimage=%lu\n", depths[d], got,
                info.h.biClrUsed, info.h.biSizeImage);
        for (k = 0; k < n; k++)
            fprintf(out, "  table %3d: %02x%02x%02x\n", k, info.c[k].rgbRed,
                    info.c[k].rgbGreen, info.c[k].rgbBlue);
        save(names[d], dib, 256 * 256 * depths[d] / 8);
    }
    DeleteDC(mem);
    DeleteObject(bmp);
    ReleaseDC(NULL, screen);
    fprintf(out, "done\n");
    fclose(out);
    return 0;
}
