/* BITS16.EXE: a Win16 program's GetBitmapBits and SetBitmapBits, with and
   without a buffer, by count. Logs C:\BITS16.LOG; DRAW16.EXE runs it. */
#include <windows.h>
#include <stdio.h>
#include <string.h>

int PASCAL WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show)
{
    static const long counts[] = {0, 1, 5, 13, 24, 100, -1};
    HDC screen = GetDC(0);
    HBITMAP b = CreateCompatibleBitmap(screen, 3, 4);
    static BYTE px[128];
    BITMAP bm;
    int i;
    FILE *out = fopen("C:\\BITS16.LOG", "w");
    GetObject(b, sizeof bm, &bm);
    fprintf(out, "bitmap 3x4, %d bits, %d bytes a row\n", bm.bmBitsPixel, bm.bmWidthBytes);
    for (i = 0; i < 7; ++i) {
        long set, got, none;
        int k, n = 0;
        set = SetBitmapBits(b, counts[i], px);
        _fmemset(px, 0xCC, sizeof px);
        got = GetBitmapBits(b, counts[i], px);
        for (k = 0; k < 128; ++k)
            n += px[k] != 0xCC;
        none = GetBitmapBits(b, counts[i], 0);
        fprintf(out, "count %ld: SetBitmapBits %ld GetBitmapBits %ld (%d changed) without a buffer %ld\n",
                counts[i], set, got, n, none);
        _fmemset(px, 0x11, sizeof px);
    }
    DeleteObject(b);
    ReleaseDC(0, screen);
    fclose(out);
    return 0;
}
