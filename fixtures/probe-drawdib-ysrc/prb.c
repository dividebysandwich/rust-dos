#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef HANDLE HDRAWDIB;
typedef HDRAWDIB (WINAPI *PFN_DrawDibOpen)(void);
typedef BOOL (WINAPI *PFN_DrawDibClose)(HDRAWDIB);
typedef BOOL (WINAPI *PFN_DrawDibDraw)(
    HDRAWDIB, HDC, int, int, int, int,
    LPBITMAPINFOHEADER, LPVOID, int, int, int, int, UINT);

static void log_px(FILE *f, const char *name, COLORREF c) {
    fprintf(f, "%s: R=%u G=%u B=%u\n", name,
            (unsigned)GetRValue(c), (unsigned)GetGValue(c), (unsigned)GetBValue(c));
}

int WINAPI WinMain(HINSTANCE hInst, HINSTANCE hPrev, LPSTR lpCmd, int nShow) {
    HMODULE mod;
    PFN_DrawDibOpen pOpen;
    PFN_DrawDibClose pClose;
    PFN_DrawDibDraw pDraw;
    FILE *f;
    HDC scr, dc;
    HBITMAP bmp, oldbmp;
    HDRAWDIB hdd;
    BITMAPINFOHEADER bih;
    unsigned char bits24[16 * 16 * 3];
    struct {
        BITMAPINFOHEADER h;
        RGBQUAD pal[256];
    } bi8;
    unsigned char bits8[16 * 16];
    int x, y;
    BOOL ok;
    (void)hInst; (void)hPrev; (void)lpCmd; (void)nShow;

    f = fopen("C:\\PRB\\PRBDD.TXT", "w");
    if (!f) return 1;

    mod = LoadLibraryA("MSVFW32.DLL");
    pOpen = (PFN_DrawDibOpen)GetProcAddress(mod, "DrawDibOpen");
    pClose = (PFN_DrawDibClose)GetProcAddress(mod, "DrawDibClose");
    pDraw = (PFN_DrawDibDraw)GetProcAddress(mod, "DrawDibDraw");

    scr = GetDC(NULL);
    dc = CreateCompatibleDC(scr);
    bmp = CreateCompatibleBitmap(scr, 32, 32);
    oldbmp = (HBITMAP)SelectObject(dc, bmp);

    /* Bottom-up 24-bit 16x16: rows 0..7 in memory (bottom visually) = BLUE (0,0,255),
       rows 8..15 in memory (top visually) = RED (255,0,0). */
    memset(&bih, 0, sizeof(bih));
    bih.biSize = sizeof(bih);
    bih.biWidth = 16;
    bih.biHeight = 16;
    bih.biPlanes = 1;
    bih.biBitCount = 24;
    bih.biCompression = BI_RGB;
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            int off = (y * 16 + x) * 3;
            if (y < 8) {
                /* bottom visually -> BLUE (BGR = 255, 0, 0) */
                bits24[off + 0] = 255; bits24[off + 1] = 0; bits24[off + 2] = 0;
            } else {
                /* top visually -> RED (BGR = 0, 0, 255) */
                bits24[off + 0] = 0; bits24[off + 1] = 0; bits24[off + 2] = 255;
            }
        }
    }

    /* Reference: StretchDIBits with ySrc=0, dySrc=8 */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    StretchDIBits(dc, 0, 0, 16, 8, 0, 0, 16, 8, bits24, (BITMAPINFO *)&bih, DIB_RGB_COLORS, SRCCOPY);
    log_px(f, "stretchdib_bu24_ysrc0", GetPixel(dc, 4, 4));

    hdd = pOpen();

    /* DrawDibDraw full bottom-up 24-bit */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 16, &bih, bits24, 0, 0, 16, 16, 0);
    fprintf(f, "dd_bu24_full_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_full_top", GetPixel(dc, 4, 2));
    log_px(f, "dd_bu24_full_bot", GetPixel(dc, 4, 12));

    /* DrawDibDraw bottom-up 24-bit sub-rect ySrc=0, dySrc=8 */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 0, 16, 8, 0);
    fprintf(f, "dd_bu24_ysrc0_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_ysrc0", GetPixel(dc, 4, 4));

    /* DrawDibDraw bottom-up 24-bit sub-rect ySrc=8, dySrc=8 */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 8, 16, 8, 0);
    fprintf(f, "dd_bu24_ysrc8_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_ysrc8", GetPixel(dc, 4, 4));

    /* DrawDibDraw bottom-up 24-bit sub-rect ySrc=4, dySrc=8 (straddles middle: top 4 RED, bot 4 BLUE) */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 4, 16, 8, 0);
    fprintf(f, "dd_bu24_ysrc4_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_ysrc4_r1", GetPixel(dc, 4, 1));
    log_px(f, "dd_bu24_ysrc4_r6", GetPixel(dc, 4, 6));

    /* DrawDibDraw bottom-up 8-bit palettized: index 1 = RED, index 2 = BLUE */
    memset(&bi8, 0, sizeof(bi8));
    bi8.h.biSize = sizeof(BITMAPINFOHEADER);
    bi8.h.biWidth = 16;
    bi8.h.biHeight = 16;
    bi8.h.biPlanes = 1;
    bi8.h.biBitCount = 8;
    bi8.h.biCompression = BI_RGB;
    bi8.h.biClrUsed = 256;
    bi8.pal[1].rgbRed = 255;
    bi8.pal[2].rgbBlue = 255;
    for (y = 0; y < 16; y++) {
        memset(&bits8[y * 16], (y < 8) ? 2 : 1, 16);
    }
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bi8.h, bits8, 0, 0, 16, 8, 0);
    fprintf(f, "dd_bu8_ysrc0_ok=%d\n", (int)ok);
    log_px(f, "dd_bu8_ysrc0", GetPixel(dc, 4, 4));

    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bi8.h, bits8, 0, 8, 16, 8, 0);
    fprintf(f, "dd_bu8_ysrc8_ok=%d\n", (int)ok);
    log_px(f, "dd_bu8_ysrc8", GetPixel(dc, 4, 4));

    /* DrawDibDraw with dxSrc=-1, dySrc=-1 and ySrc=0 vs ySrc=8 */
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, -1, -1, &bih, bits24, 0, 0, -1, -1, 0);
    fprintf(f, "dd_bu24_neg1_ok=%d\n", (int)ok);
    log_px(f, "dd_bu24_neg1_top", GetPixel(dc, 4, 2));
    log_px(f, "dd_bu24_neg1_bot", GetPixel(dc, 4, 12));

    /* Top-down 24-bit (biHeight = -16): rows 0..7 in memory (top) = GREEN, rows 8..15 (bottom) = YELLOW */
    bih.biHeight = -16;
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) {
            int off = (y * 16 + x) * 3;
            if (y < 8) {
                /* GREEN (BGR = 0, 255, 0) */
                bits24[off + 0] = 0; bits24[off + 1] = 255; bits24[off + 2] = 0;
            } else {
                /* YELLOW (BGR = 0, 255, 255) */
                bits24[off + 0] = 0; bits24[off + 1] = 255; bits24[off + 2] = 255;
            }
        }
    }
    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 0, 16, 8, 0);
    fprintf(f, "dd_td24_ysrc0_ok=%d\n", (int)ok);
    log_px(f, "dd_td24_ysrc0", GetPixel(dc, 4, 4));

    PatBlt(dc, 0, 0, 32, 32, BLACKNESS);
    ok = pDraw(hdd, dc, 0, 0, 16, 8, &bih, bits24, 0, 8, 16, 8, 0);
    fprintf(f, "dd_td24_ysrc8_ok=%d\n", (int)ok);
    log_px(f, "dd_td24_ysrc8", GetPixel(dc, 4, 4));

    pClose(hdd);
    SelectObject(dc, oldbmp);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(NULL, scr);
    FreeLibrary(mod);
    fprintf(f, "done\n");
    fclose(f);
    return 0;
}
